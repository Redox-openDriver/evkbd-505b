use std::ffi::CString;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use drv_i18n::{Catalog, Fail, Msg, as_msg};
use evkbd_core::light::{Rgb, vivid};
use evkbd_linux::newm;

type BoxError = Box<dyn std::error::Error>;

const SETTLE_MS: libc::c_int = 300;
const RETRY_MS: libc::c_int = 5000;
const ANSWER_WAIT: Duration = Duration::from_secs(2);
const EVENT_HEAD: usize = 16;

enum Change {
    Quiet,
    Touched,
    Gone,
}

struct Watch(libc::c_int);

impl Watch {
    fn new(folder: &Path) -> io::Result<Watch> {
        let path = CString::new(folder.as_os_str().as_bytes())?;
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let watch = Watch(fd);
        let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_DELETE | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;
        if unsafe { libc::inotify_add_watch(fd, path.as_ptr(), mask) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(watch)
    }

    fn wait(&self, millis: libc::c_int) -> Change {
        let mut ready = libc::pollfd { fd: self.0, events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut ready, 1, millis) } <= 0 {
            return Change::Quiet;
        }
        let mut buffer = [0u8; 4096];
        let read = unsafe { libc::read(self.0, buffer.as_mut_ptr().cast(), buffer.len()) };
        let Ok(read) = usize::try_from(read) else { return Change::Gone };
        let word = |at: usize| u32::from_ne_bytes([buffer[at], buffer[at + 1], buffer[at + 2], buffer[at + 3]]);
        let mut at = 0;
        while at + EVENT_HEAD <= read {
            if word(at + 4) & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF | libc::IN_IGNORED) != 0 {
                return Change::Gone;
            }
            at += EVENT_HEAD + word(at + 12) as usize;
        }
        Change::Touched
    }

    fn settle(&self) -> bool {
        loop {
            match self.wait(SETTLE_MS) {
                Change::Quiet => return true,
                Change::Gone => return false,
                Change::Touched => {}
            }
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

fn hex(color: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", color.0, color.1, color.2)
}

fn paint(color: Rgb) -> io::Result<()> {
    let path = evkbd_linux::socket_path().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    stream.write_all(format!("paint {}\n", hex(color)).as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    match answer.trim() {
        "ok" => Ok(()),
        other => Err(io::Error::other(other.to_string())),
    }
}

struct Follower<'a> {
    catalog: &'a Catalog,
    shown: Option<Rgb>,
    told_absent: bool,
}

impl Follower<'_> {
    fn say(&self, message: Msg) {
        eprintln!("{}", self.catalog.render(&message));
    }

    fn follow(&mut self, folder: &Path) -> bool {
        let Some(screen) = newm::read_screen_color(folder) else { return true };
        let keys = vivid(screen);
        if self.shown == Some(keys) {
            return true;
        }
        match paint(keys) {
            Ok(()) => {
                self.shown = Some(keys);
                self.told_absent = false;
                self.say(Msg::new("fol-painted").arg("color", hex(keys)).arg("screen", hex(screen)));
                true
            }
            Err(_) => {
                if !self.told_absent {
                    self.told_absent = true;
                    self.say(Msg::new("fol-no-service"));
                }
                false
            }
        }
    }
}

fn run(catalog: &Catalog) -> Result<(), BoxError> {
    let folder = newm::colours_folder().ok_or_else(|| Fail::new("fol-no-home"))?;
    let mut follower = Follower { catalog, shown: None, told_absent: false };
    let mut told_waiting = false;
    loop {
        let watch = match Watch::new(&folder) {
            Ok(watch) => watch,
            Err(_) => {
                if !told_waiting {
                    told_waiting = true;
                    follower.say(Msg::new("fol-waiting").arg("folder", folder.display()));
                }
                std::thread::sleep(Duration::from_millis(RETRY_MS as u64));
                continue;
            }
        };
        told_waiting = false;
        follower.say(Msg::new("fol-watching").arg("folder", folder.display()));
        loop {
            let done = follower.follow(&folder);
            let alive = match watch.wait(if done { -1 } else { RETRY_MS }) {
                Change::Quiet => true,
                Change::Touched => watch.settle(),
                Change::Gone => false,
            };
            if !alive {
                break;
            }
        }
    }
}

fn main() -> ExitCode {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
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
