use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drv_i18n::{Catalog, Fail, Msg, as_msg};
use evkbd_core::api::{self, MAX_LINE, Problem, Request};
use evkbd_core::effect::Effect;
use evkbd_core::engine::{Engine, Output, Scene};
use evkbd_core::keys::{self, Layout, TABLE};
use evkbd_core::light::{FROM_SIX_AND_SEVEN, Rgb, Transition};
use evkbd_core::proto::Read as Command;
use evkbd_core::proto::Write as Store;
use evkbd_core::record;
use evkbd_linux::Channel;
use evkbd_linux::launcher::{self, Refusal};
use evkbd_linux::typist::{self, Trouble};
use std::sync::mpsc::{Receiver, Sender, channel};

type BoxError = Box<dyn std::error::Error>;

const CONFIG_SPAN: usize = record::FIRST_PROFILE + record::PROFILES as usize * record::PROFILE;
const RETRY_MS: u64 = 1000;
const IDLE_MS: u64 = 1000;
const CLIENT_TIMEOUT: Duration = Duration::from_millis(300);
const LEARN_MS: u64 = 15_000;
const LAUNCH_GAP_MS: u64 = 1000;
const KEPT_BACKUPS: usize = 20;

static STOP: AtomicBool = AtomicBool::new(false);

type Typed = Result<usize, Trouble>;

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

struct Keyboard {
    channel: Channel,
    engine: Engine,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Memory {
    color: Option<Rgb>,
    effect: Effect,
}

impl Memory {
    fn read(text: &str) -> Memory {
        let mut memory = Memory::default();
        for line in text.lines() {
            let mut words = line.split_ascii_whitespace();
            match (words.next(), words.next()) {
                (Some("color"), Some(value)) => memory.color = Rgb::parse(value),
                (Some("effect"), Some(name)) => memory.effect = Effect::from_name(name).unwrap_or_default(),
                (Some(value), None) => memory.color = memory.color.or(Rgb::parse(value)),
                _ => {}
            }
        }
        memory
    }

    fn text(&self) -> String {
        let color = self.color.map(|color| format!("color {}\n", hex(color))).unwrap_or_default();
        format!("{color}effect {}\n", self.effect.name())
    }
}

struct Service<'a> {
    catalog: &'a Catalog,
    started: Instant,
    keyboard: Option<Keyboard>,
    released: bool,
    retry_at: u64,
    memory: Memory,
    state: Option<PathBuf>,
    learner: Option<(UnixStream, u64)>,
    launched: Vec<(u16, u64)>,
    capacity: u8,
    typed: (Sender<Typed>, Receiver<Typed>),
}

fn hex(color: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", color.0, color.1, color.2)
}

impl Service<'_> {
    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    fn say(&self, message: Msg) {
        eprintln!("{}", self.catalog.render(&message));
    }

    fn connect(&mut self) -> Option<Keyboard> {
        let node = evkbd_linux::find(Path::new(evkbd_linux::HIDRAW)).ok()?.into_iter().find(|node| node.vendor_channel)?.device;
        let mut channel = Channel::open(&node).ok()?;
        let config = channel.read(Command::Config, CONFIG_SPAN).ok()?;
        self.capacity = channel.read(Command::Info, record::INFO).ok().and_then(|bytes| record::info(&bytes)).map_or(0, |info| info.macro_blocks);
        let visible = record::profile(&config, record::active(&config)).and_then(|profile| profile.visible_color()).map(|[r, g, b]| Rgb(r, g, b));
        let start = visible.or(self.memory.color).unwrap_or_default();
        let mut engine = Engine::take_over(start);
        let wanted = Scene { color: self.memory.color.unwrap_or(start), effect: self.memory.effect };
        if wanted != engine.scene() {
            engine.show(self.now(), wanted, Transition::new(wanted.color, FROM_SIX_AND_SEVEN));
        }
        self.say(match visible {
            Some(color) => Msg::new("svc-keyboard-taken").arg("node", node.display()).arg("color", hex(color)),
            None => Msg::new("svc-keyboard-taken-moving").arg("node", node.display()),
        });
        Some(Keyboard { channel, engine })
    }

    fn tick(&mut self) -> u64 {
        let now = self.now();
        if self.keyboard.is_none() && !self.released && now >= self.retry_at {
            self.keyboard = self.connect();
            if self.keyboard.is_none() {
                self.retry_at = now + RETRY_MS;
            }
        }
        let Some(keyboard) = self.keyboard.as_mut() else { return RETRY_MS.min(IDLE_MS) };
        if keyboard.channel.disturbed() {
            keyboard.engine.resend();
        }
        let (output, wait) = keyboard.engine.tick(now);
        let sent = match output {
            Output::Frame => keyboard.channel.stream(keyboard.engine.shown()),
            Output::KeepAlive => keyboard.channel.keep_alive(),
            Output::Nothing => Ok(()),
        };
        if sent.is_err() {
            self.keyboard = None;
            self.retry_at = now + RETRY_MS;
            self.say(Msg::new("svc-keyboard-lost"));
            return RETRY_MS;
        }
        wait
    }

    fn keys(&mut self) {
        let now = self.now();
        if let Some((_, deadline)) = &self.learner
            && now >= *deadline
        {
            self.reply_learner(format!("error {}", Problem::Timeout.code()));
        }
        let Some(keyboard) = self.keyboard.as_mut() else { return };
        if keyboard.channel.drain().is_err() {
            self.keyboard = None;
            self.retry_at = now + RETRY_MS;
            self.say(Msg::new("svc-keyboard-lost"));
            return;
        }
        for usage in keyboard.channel.pressed() {
            if self.learner.is_some() {
                self.reply_learner(format!("ok {usage:04x}"));
                continue;
            }
            if (keys::TEXT_BASE..keys::TEXT_BASE + keys::TEXT_LIMIT).contains(&usage) {
                self.type_text(usage);
                continue;
            }
            self.launch(usage, now);
        }
        while let Ok(result) = self.typed.1.try_recv() {
            self.say(match result {
                Ok(count) => Msg::new("svc-typed").num("count", count),
                Err(Trouble::NoDisplay) => Msg::new("svc-type-no-display"),
                Err(Trouble::Unsupported) => Msg::new("svc-type-unsupported"),
                Err(Trouble::Lost(detail)) => Msg::new("svc-type-failed").arg("detail", detail),
                Err(Trouble::Memory(error)) => Msg::new("svc-type-failed").arg("detail", error),
            });
        }
    }

    fn type_text(&mut self, usage: u16) {
        let Some(applied) = evkbd_linux::applied_path() else { return };
        let Some(layout) = std::fs::read_to_string(&applied).ok().and_then(|text| Layout::parse(&text).ok()) else { return };
        let Some(text) = layout.text_for(usage).map(str::to_string) else { return };
        let sender = self.typed.0.clone();
        std::thread::spawn(move || {
            let count = text.chars().count();
            let _ = sender.send(typist::type_text(&text).map(|()| count));
        });
    }

    fn reply_learner(&mut self, line: String) {
        if let Some((mut stream, _)) = self.learner.take() {
            let _ = stream.write_all((line + "\n").as_bytes());
        }
    }

    fn launch(&mut self, usage: u16, now: u64) {
        if self.launched.iter().any(|&(known, at)| known == usage && now.saturating_sub(at) < LAUNCH_GAP_MS) {
            return;
        }
        self.launched.retain(|&(known, _)| known != usage);
        self.launched.push((usage, now));
        let Some(path) = evkbd_linux::launch_path() else { return };
        let launchers = match launcher::load(&path) {
            Ok(launchers) => launchers,
            Err(refusal) => return self.refused(&refusal),
        };
        let Some(program) = launchers.for_usage(usage) else { return };
        match launcher::launch(program) {
            Ok(pid) => self.say(Msg::new("svc-launched").arg("name", &program.name).arg("path", &program.path).num("pid", pid)),
            Err(refusal) => self.refused(&refusal),
        }
    }

    fn refused(&self, refusal: &Refusal) {
        self.say(match refusal {
            Refusal::Unsafe(path) => Msg::new("svc-launch-unsafe").arg("file", path),
            Refusal::Broken(detail) => Msg::new("svc-launch-broken").arg("detail", detail),
            Refusal::Missing(path) => Msg::new("svc-launch-missing").arg("path", path),
            Refusal::Changed(path) => Msg::new("svc-launch-changed").arg("path", path),
            Refusal::Failed(path, error) => Msg::new("svc-launch-failed").arg("path", path).arg("detail", error),
        });
    }

    fn written(&self, name: &str) -> Option<PathBuf> {
        Some(self.state.as_ref()?.parent()?.join(name))
    }

    fn backup(&self, table: &[u8]) -> Result<(), std::io::Error> {
        let folder = self.written("keymaps").ok_or_else(|| std::io::Error::from(ErrorKind::NotFound))?;
        std::fs::create_dir_all(&folder)?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.as_millis()).unwrap_or(0);
        std::fs::write(folder.join(format!("{stamp}.bin")), table)?;
        let mut kept: Vec<_> = std::fs::read_dir(&folder)?.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect();
        kept.sort();
        let excess = kept.len().saturating_sub(KEPT_BACKUPS);
        for old in kept.into_iter().take(excess) {
            let _ = std::fs::remove_file(old);
        }
        Ok(())
    }

    fn store(&mut self, restore: bool) -> Result<usize, Problem> {
        let mut applied_text = String::new();
        let (table, blob) = if restore {
            (keys::FACTORY, None)
        } else {
            let path = evkbd_linux::keys_path().ok_or(Problem::KeysUnsafe)?;
            if !launcher::private(&path) {
                return Err(Problem::KeysUnsafe);
            }
            let text = std::fs::read_to_string(&path).map_err(|_| Problem::KeysUnsafe)?;
            let layout = Layout::parse(&text).map_err(|_| Problem::KeysBroken)?;
            applied_text = text;
            let capacity = usize::from(self.capacity) * 128;
            let blob = if layout.macros.is_empty() { None } else { Some(layout.macro_blob(capacity).map_err(|_| Problem::KeysBroken)?) };
            (layout.table(), blob)
        };
        let keymap_record = self.written("keymap.bin").ok_or(Problem::WriteFailed)?;
        let macros_record = self.written("macros.bin").ok_or(Problem::WriteFailed)?;
        let previous = std::fs::read(&keymap_record).ok().filter(|bytes| bytes.len() == TABLE).unwrap_or_else(|| keys::FACTORY.to_vec());
        self.backup(&previous).map_err(|_| Problem::WriteFailed)?;
        let keyboard = self.keyboard.as_mut().ok_or(Problem::NoKeyboard)?;
        if let Some(blob) = blob
            && std::fs::read(&macros_record).ok().as_deref() != Some(blob.as_slice())
        {
            keyboard.channel.session(Store::Macros, &blob).map_err(|_| Problem::WriteFailed)?;
            std::fs::write(&macros_record, &blob).map_err(|_| Problem::WriteFailed)?;
        }
        if previous != table {
            keyboard.channel.session(Store::Keymap, &table).map_err(|_| Problem::WriteFailed)?;
            std::fs::write(&keymap_record, table).map_err(|_| Problem::WriteFailed)?;
        }
        keyboard.engine.resend();
        let applied = evkbd_linux::applied_path().ok_or(Problem::WriteFailed)?;
        std::fs::write(&applied, applied_text).map_err(|_| Problem::WriteFailed)?;
        Ok(keys::differs(&table))
    }

    fn remember(&mut self, memory: Memory) {
        self.memory = memory;
        let Some(path) = self.state.as_ref() else { return };
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, memory.text()));
        if let Err(e) = written {
            self.say(Msg::new("svc-state-failed").arg("file", path.display()).arg("detail", e));
        }
    }

    fn answer(&mut self, line: &str) -> String {
        match api::parse(line) {
            Ok(Request::Paint(transition)) => {
                self.remember(Memory { color: Some(transition.to), ..self.memory });
                self.released = false;
                let now = self.now();
                match self.keyboard.as_mut() {
                    Some(keyboard) => keyboard.engine.paint(now, transition),
                    None => self.retry_at = 0,
                }
                String::from("ok")
            }
            Ok(Request::Play(choice, sweep)) => {
                let effect = choice.resolve(self.memory.effect);
                self.remember(Memory { effect, ..self.memory });
                self.released = false;
                let now = self.now();
                match self.keyboard.as_mut() {
                    Some(keyboard) => {
                        let scene = Scene { effect, ..keyboard.engine.scene() };
                        keyboard.engine.show(now, scene, sweep.onto(scene.color));
                    }
                    None => self.retry_at = 0,
                }
                format!("ok {}", effect.name())
            }
            Ok(Request::Status) => {
                let (presence, motion) = match (&self.keyboard, self.released) {
                    (Some(keyboard), _) => ("keyboard", if keyboard.engine.moving() { "moving" } else { "resting" }),
                    (None, true) => ("released", "resting"),
                    (None, false) => ("absent", "resting"),
                };
                let color = self.keyboard.as_ref().map(|keyboard| keyboard.engine.scene().color).or(self.memory.color).unwrap_or_default();
                format!("ok {} {presence} {motion} {}", hex(color), self.memory.effect.name())
            }
            Ok(Request::Release) => {
                self.released = true;
                self.keyboard = None;
                String::from("ok")
            }
            Ok(Request::Learn) => format!("error {}", Problem::Busy.code()),
            Ok(request @ (Request::Apply | Request::Restore)) => match self.store(request == Request::Restore) {
                Ok(changed) => format!("ok {changed}"),
                Err(problem) => format!("error {}", problem.code()),
            },
            Err(problem) => format!("error {}", problem.code()),
        }
    }

    fn learn(&mut self, mut stream: UnixStream) {
        let refusal = match (&self.keyboard, &self.learner) {
            (None, _) => Some(Problem::NoKeyboard),
            (_, Some(_)) => Some(Problem::Busy),
            _ => None,
        };
        match refusal {
            Some(problem) => {
                let _ = stream.write_all(format!("error {}\n", problem.code()).as_bytes());
            }
            None => self.learner = Some((stream, self.now() + LEARN_MS)),
        }
    }

    fn serve(&mut self, mut stream: UnixStream) {
        let peer = peer_uid(&stream);
        if peer != Some(unsafe { libc::getuid() }) {
            return;
        }
        let _ = stream.set_read_timeout(Some(CLIENT_TIMEOUT));
        let mut buffer = Vec::with_capacity(MAX_LINE + 1);
        let mut byte = [0u8; 1];
        while buffer.len() <= MAX_LINE {
            match stream.read(&mut byte) {
                Ok(1) if byte[0] != b'\n' => buffer.push(byte[0]),
                _ => break,
            }
        }
        if std::str::from_utf8(&buffer).ok().and_then(|line| api::parse(line).ok()) == Some(Request::Learn) {
            return self.learn(stream);
        }
        let reply = match std::str::from_utf8(&buffer) {
            Ok(line) if buffer.len() <= MAX_LINE => self.answer(line),
            Ok(_) => format!("error {}", Problem::TooLong.code()),
            Err(_) => format!("error {}", Problem::UnknownCommand.code()),
        };
        let _ = stream.write_all((reply + "\n").as_bytes());
    }
}

fn peer_uid(stream: &UnixStream) -> Option<libc::uid_t> {
    let mut credentials = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut length = size_of::<libc::ucred>() as libc::socklen_t;
    let result = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut credentials).cast(), &mut length) };
    (result == 0).then_some(credentials.uid)
}

fn wait_for(listener: &UnixListener, keyboard: Option<std::os::fd::RawFd>, millis: u64) {
    let mut polls = [
        libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: keyboard.unwrap_or(-1), events: libc::POLLIN, revents: 0 },
    ];
    unsafe { libc::poll(polls.as_mut_ptr(), 2, millis.clamp(1, IDLE_MS) as libc::c_int) };
}

fn run(catalog: &Catalog) -> Result<(), BoxError> {
    let path = evkbd_linux::socket_path().ok_or_else(|| Fail::new("svc-no-runtime-dir"))?;
    if UnixStream::connect(&path).is_ok() {
        return Err(Fail::new("svc-already-running").arg("socket", path.display()).into());
    }
    let _ = std::fs::remove_file(&path);
    let previous = unsafe { libc::umask(0o077) };
    let bound = UnixListener::bind(&path);
    unsafe { libc::umask(previous) };
    let listener = bound.map_err(|e| Fail::new("svc-bind-failed").arg("socket", path.display()).arg("detail", e))?;
    listener.set_nonblocking(true)?;
    let state = evkbd_linux::state_path();
    let memory = state.as_ref().and_then(|file| std::fs::read_to_string(file).ok()).map(|text| Memory::read(&text)).unwrap_or_default();
    let mut service = Service {
        catalog,
        started: Instant::now(),
        keyboard: None,
        released: false,
        retry_at: 0,
        memory,
        state,
        learner: None,
        launched: Vec::new(),
        capacity: 0,
        typed: channel(),
    };
    service.say(Msg::new("svc-listening").arg("socket", path.display()));
    while !STOP.load(Ordering::SeqCst) {
        let wait = service.tick();
        service.keys();
        let keyboard = service.keyboard.as_ref().map(|keyboard| keyboard.channel.raw_fd());
        wait_for(&listener, keyboard, wait);
        service.keys();
        loop {
            match listener.accept() {
                Ok((stream, _)) => service.serve(stream),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }
    drop(service.keyboard.take());
    let _ = std::fs::remove_file(&path);
    service.say(Msg::new("svc-stopped"));
    Ok(())
}

fn main() -> ExitCode {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        libc::signal(libc::SIGCHLD, libc::SIG_IGN);
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }
    let catalog = evkbd_linux::catalog();
    match run(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", catalog.render(&as_msg(e.as_ref(), "dev-error")));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_file_keeps_colour_and_effect_and_still_reads_a_bare_colour() {
        let memory = Memory { color: Some(Rgb(0xff, 0x6f, 0xae)), effect: Effect::Shimmer };
        assert_eq!(memory.text(), "color ff6fae\neffect shimmer\n");
        assert_eq!(Memory::read(&memory.text()), memory);
        assert_eq!(Memory::read("ff6b00\n"), Memory { color: Some(Rgb(0xff, 0x6b, 0x00)), effect: Effect::Steady });
        assert_eq!(Memory::read("effect tide\n"), Memory { color: None, effect: Effect::Tide });
        assert_eq!(Memory::default().text(), "effect steady\n");
        assert_eq!(Memory::read("effect disco\ncolor nonsense\n"), Memory::default());
    }
}
