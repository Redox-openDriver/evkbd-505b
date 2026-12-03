use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use drv_i18n::{Catalog, Fail, Msg, as_msg};
use evkbd_core::light::{FROM_SIX_AND_SEVEN, Frame, Rgb, Spread, Transition, filled};
use evkbd_core::proto::{self, Read};
use evkbd_core::record::{self, Mode};
use evkbd_linux::Channel;
use evkbd_linux::typist::{self, Trouble};
use std::time::{Duration, Instant};

type BoxError = Box<dyn std::error::Error>;

const CONFIG_BACKUP: usize = 128;
const FRAME_TIME: Duration = Duration::from_millis(33);
const DEFAULT_HOLD: f32 = 5.0;
const DEFAULT_SPEED: f32 = 8.0;

struct Session {
    channel: Channel,
    log: Vec<String>,
}

impl Session {
    fn ask(&mut self, command: Read, length: u8, offset: u16) -> Result<Vec<u8>, BoxError> {
        let request = proto::read_request(command, length, offset);
        let answer =
            self.channel.exchange(&request).map_err(|e| Fail::new("dev-exchange-failed").arg("command", format!("{:#04x}", command as u8)).arg("detail", e))?;
        self.log.push(format!("> {}\n< {}", evkbd_linux::hex(&request), evkbd_linux::hex(&answer)));
        let reply = proto::reply(&answer).ok_or_else(|| Fail::new("dev-reply-broken").arg("command", format!("{:#04x}", command as u8)))?;
        if reply.failed() {
            return Err(Fail::new("dev-reply-refused")
                .arg("command", format!("{:#04x}", command as u8))
                .arg("status", format!("{:#04x}", reply.status))
                .into());
        }
        Ok(reply.data[..usize::from(request[4]).min(reply.data.len())].to_vec())
    }

    fn read(&mut self, command: Read, total: usize) -> Result<Vec<u8>, BoxError> {
        let mut out = Vec::with_capacity(total);
        for (offset, length) in proto::chunks(total) {
            out.extend(self.ask(command, length, offset)?);
        }
        Ok(out)
    }
}

fn vendor_node() -> Result<PathBuf, BoxError> {
    let nodes =
        evkbd_linux::find(Path::new(evkbd_linux::HIDRAW)).map_err(|e| Fail::new("dev-read-failed").arg("file", evkbd_linux::HIDRAW).arg("detail", e))?;
    nodes.into_iter().find(|node| node.vendor_channel).map(|node| node.device).ok_or_else(|| Fail::new("dev-no-keyboard").into())
}

fn show_info(catalog: &Catalog) -> Result<(), BoxError> {
    let say = |message: Msg| println!("{}", catalog.render(&message));
    let nodes =
        evkbd_linux::find(Path::new(evkbd_linux::HIDRAW)).map_err(|e| Fail::new("dev-read-failed").arg("file", evkbd_linux::HIDRAW).arg("detail", e))?;
    if nodes.is_empty() {
        return Err(Fail::new("dev-no-keyboard").into());
    }
    for node in &nodes {
        let access = std::fs::OpenOptions::new().read(true).write(true).open(&node.device).is_ok();
        let key = match (node.vendor_channel, access) {
            (true, true) => "dev-node-vendor-open",
            (true, false) => "dev-node-vendor-closed",
            (false, _) => "dev-node-keys",
        };
        say(Msg::new(key).arg("node", node.device.display()));
    }
    say(Msg::new(if Path::new(evkbd_linux::RULES).exists() { "dev-rules-present" } else { "dev-rules-missing" }));
    say(Msg::new(if Path::new(evkbd_linux::HWDB).exists() { "dev-hwdb-present" } else { "dev-hwdb-missing" }));
    Ok(())
}

const MODE_KEYS: [&str; 18] = [
    "dev-mode-1",
    "dev-mode-2",
    "dev-mode-3",
    "dev-mode-4",
    "dev-mode-5",
    "dev-mode-6",
    "dev-mode-7",
    "dev-mode-8",
    "dev-mode-9",
    "dev-mode-10",
    "dev-mode-11",
    "dev-mode-12",
    "dev-mode-13",
    "dev-mode-14",
    "dev-mode-15",
    "dev-mode-16",
    "dev-mode-17",
    "dev-mode-18",
];

fn mode_message(catalog: &Catalog, mode: Mode) -> Msg {
    let named = |key: &str| Msg::new("dev-mode").arg("name", catalog.text(key));
    match mode {
        Mode::Builtin(number) => named(MODE_KEYS[usize::from(number) - 1]),
        Mode::Custom => named("dev-mode-custom"),
        Mode::Host => named("dev-mode-host"),
        Mode::Unknown(value) => Msg::new("dev-mode-unknown").arg("value", format!("{value:#04x}")),
    }
}

fn probe(catalog: &Catalog) -> Result<(), BoxError> {
    let say = |message: Msg| println!("{}", catalog.render(&message));
    if !Path::new(evkbd_linux::HWDB).exists() {
        return Err(Fail::new("dev-probe-needs-hwdb").into());
    }
    let node = vendor_node()?;
    let channel = Channel::open(&node).map_err(|e| Fail::new("dev-open-failed").arg("node", node.display()).arg("detail", e))?;
    let mut session = Session { channel, log: Vec::new() };
    session.ask(Read::Begin, 0, 0)?;
    let gathered = (|| -> Result<_, BoxError> {
        let info_bytes = session.read(Read::Info, record::INFO)?;
        let info = record::info(&info_bytes).ok_or_else(|| Fail::new("dev-info-broken").arg("bytes", evkbd_linux::hex(&info_bytes)))?;
        let slots = usize::from(info.slots);
        let keys = session.read(Read::KeyTable, slots * 3)?;
        let leds = session.read(Read::LedTable, slots)?;
        let config = session.read(Read::Config, CONFIG_BACKUP)?;
        Ok((info_bytes, info, keys, leds, config))
    })();
    let closed = session.ask(Read::End, 0, 0);
    let (info_bytes, info, keys, leds, config) = gathered?;
    closed?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_secs()).unwrap_or(0);
    let home = std::env::var_os("HOME").ok_or_else(|| Fail::new("dev-no-home"))?;
    let folder = Path::new(&home).join(".local/share/evkbd-505b/backups").join(stamp.to_string());
    std::fs::create_dir_all(&folder).map_err(|e| Fail::new("dev-save-failed").arg("file", folder.display()).arg("detail", e))?;
    for (name, bytes) in [("info.bin", &info_bytes), ("keys.bin", &keys), ("leds.bin", &leds), ("config.bin", &config)] {
        std::fs::write(folder.join(name), bytes).map_err(|e| Fail::new("dev-save-failed").arg("file", folder.join(name).display()).arg("detail", e))?;
    }
    std::fs::write(folder.join("exchange.txt"), session.log.join("\n") + "\n")
        .map_err(|e| Fail::new("dev-save-failed").arg("file", folder.display()).arg("detail", e))?;
    say(Msg::new("dev-probe-saved").arg("folder", folder.display()));
    say(Msg::new("dev-info").num("slots", info.slots).num("macro", info.macro_bytes()).arg("raw", evkbd_linux::hex(&info.raw)));
    let lit = leds.iter().filter(|&&led| led != 0xff).count();
    let identity = leds.iter().enumerate().all(|(slot, &led)| led == 0xff || usize::from(led) == slot);
    say(Msg::new(if identity { "dev-leds-identity" } else { "dev-leds-shuffled" }).num("lit", lit).num("slots", leds.len()));
    let assigned = keys.chunks(3).filter(|key| key.iter().any(|&byte| byte != 0)).count();
    say(Msg::new("dev-keys").num("assigned", assigned));
    let active = record::active(&config);
    match record::profile(&config, active) {
        Some(profile) => {
            say(Msg::new("dev-profile").num("number", u32::from(active) + 1).arg("raw", evkbd_linux::hex(&config[..1])));
            say(mode_message(catalog, profile.mode));
            say(Msg::new("dev-lighting")
                .num("brightness", profile.brightness)
                .num("speed", profile.speed)
                .arg("color", format!("{:02x}{:02x}{:02x}", profile.color[0], profile.color[1], profile.color[2])));
            match profile.visible_color() {
                Some([r, g, b]) => say(Msg::new("dev-visible").arg("color", format!("{r:02x}{g:02x}{b:02x}"))),
                None => say(Msg::new("dev-visible-changing")),
            }
        }
        None => say(Msg::new("dev-profile-broken").num("number", u32::from(active) + 1)),
    }
    Ok(())
}

fn colour(text: &str) -> Result<Rgb, BoxError> {
    Rgb::parse(text).ok_or_else(|| Fail::new("dev-bad-colour").arg("value", text).into())
}

fn wave(catalog: &Catalog, options: &[String]) -> Result<(), BoxError> {
    let mut to = None;
    let mut from = Rgb(255, 255, 255);
    let mut spread = FROM_SIX_AND_SEVEN;
    let mut hold = DEFAULT_HOLD;
    let mut speed = DEFAULT_SPEED;
    let mut words = options.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--from" => from = colour(words.next().ok_or_else(|| Fail::new("dev-bad-option").arg("value", "--from"))?)?,
            "--down" => spread = Spread::Downward,
            "--all" => spread = Spread::Everywhere,
            "--speed" => {
                let value = words.next().ok_or_else(|| Fail::new("dev-bad-option").arg("value", "--speed"))?;
                speed = value.parse::<f32>().ok().filter(|keys| (0.5..=100.0).contains(keys)).ok_or_else(|| Fail::new("dev-bad-option").arg("value", value))?;
            }
            "--hold" => {
                let value = words.next().ok_or_else(|| Fail::new("dev-bad-option").arg("value", "--hold"))?;
                hold = value
                    .parse::<f32>()
                    .ok()
                    .filter(|seconds| (0.0..=600.0).contains(seconds))
                    .ok_or_else(|| Fail::new("dev-bad-option").arg("value", value))?;
            }
            other => to = Some(colour(other)?),
        }
    }
    let to = to.ok_or_else(|| Fail::new("dev-wave-needs-colour"))?;
    let node = vendor_node()?;
    let mut channel = Channel::open(&node).map_err(|e| Fail::new("dev-open-failed").arg("node", node.display()).arg("detail", e))?;
    let transition = Transition { speed, ..Transition::new(to, spread) };
    let base = filled(from);
    let travel = transition.seconds();
    let started = Instant::now();
    let mut frame = Frame::default();
    let mut frames = 0u32;
    loop {
        let elapsed = started.elapsed().as_secs_f32();
        if elapsed > travel + hold {
            break;
        }
        transition.render(&base, elapsed, &mut frame);
        channel.stream(&frame).map_err(|e| Fail::new("dev-stream-failed").arg("detail", e))?;
        frames += 1;
        let next = started + FRAME_TIME * frames;
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    println!("{}", catalog.render(&Msg::new("dev-wave-done").num("frames", frames).arg("travel", format!("{travel:.1}")).arg("hold", format!("{hold:.1}"))));
    Ok(())
}

fn type_text(catalog: &Catalog, words: &[String]) -> Result<(), BoxError> {
    let text = words.join(" ");
    if text.is_empty() {
        return Err(Fail::new("dev-type-empty").into());
    }
    let text = text.replace("\\n", "\n");
    match typist::type_text(&text) {
        Ok(()) => {
            println!("{}", catalog.render(&Msg::new("dev-typed").num("count", text.chars().count())));
            Ok(())
        }
        Err(Trouble::NoDisplay) => Err(Fail::new("dev-type-no-display").into()),
        Err(Trouble::Unsupported) => Err(Fail::new("dev-type-unsupported").into()),
        Err(Trouble::Lost(detail)) => Err(Fail::new("dev-type-failed").arg("detail", detail).into()),
        Err(Trouble::Memory(error)) => Err(Fail::new("dev-type-failed").arg("detail", error).into()),
    }
}

fn run(catalog: &Catalog) -> Result<(), BoxError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("info") => show_info(catalog),
        Some("probe") => probe(catalog),
        Some("wave") => wave(catalog, &args[1..]),
        Some("type") => type_text(catalog, &args[1..]),
        None | Some("help" | "--help" | "-h") => {
            println!("{}", catalog.text("dev-usage"));
            Ok(())
        }
        Some(other) => Err(Fail::new("dev-bad-option").arg("value", other).into()),
    }
}

fn main() -> ExitCode {
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let catalog = evkbd_linux::catalog();
    match run(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", catalog.render(&as_msg(e.as_ref(), "dev-error")));
            ExitCode::FAILURE
        }
    }
}
