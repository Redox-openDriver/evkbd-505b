use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use evkbd_core::launch::{self, Consumer};
use evkbd_core::layout::FN_KEY;
use evkbd_core::proto::{self, PACKET, REPORT_ID, Read as Command};

pub mod launcher;
pub mod newm;
pub mod typist;

pub const LOCALES: [(&str, &str); 2] = [("ru", include_str!("../../locales/ru.ftl")), ("en", include_str!("../../locales/en.ftl"))];
pub const HIDRAW: &str = "/sys/class/hidraw";
pub const HWDB: &str = "/etc/udev/hwdb.d/70-evkbd-505b.hwdb";
pub const RULES: &str = "/etc/udev/rules.d/70-evkbd-505b.rules";
pub const SOCKET: &str = "evkbd.sock";
const SPARE_LIGHT: u16 = 127;
const VENDOR_PAGE: [u8; 3] = [0x06, 0x1c, 0xff];
const REPLY_TIMEOUT: Duration = Duration::from_millis(1000);
const ECHO_MISSES: u32 = 2;
const SLOW_REPLY: Duration = Duration::from_millis(50);

pub fn catalog() -> drv_i18n::Catalog {
    drv_i18n::Catalog::new(&LOCALES)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub device: PathBuf,
    pub vendor_channel: bool,
}

fn ours(uevent: &str) -> bool {
    let wanted = format!("HID_ID=0003:{:08X}:{:08X}", proto::VENDOR, proto::PRODUCT);
    uevent.lines().any(|line| line.eq_ignore_ascii_case(&wanted))
}

pub fn find(root: &Path) -> io::Result<Vec<Node>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let Ok(uevent) = std::fs::read_to_string(entry.path().join("device/uevent")) else { continue };
        if !ours(&uevent) {
            continue;
        }
        let descriptor = std::fs::read(entry.path().join("device/report_descriptor")).unwrap_or_default();
        let vendor_channel = descriptor.windows(VENDOR_PAGE.len()).any(|window| window == VENDOR_PAGE);
        found.push(Node { device: Path::new("/dev").join(entry.file_name()), vendor_channel });
    }
    found.sort_by(|a, b| a.device.cmp(&b.device));
    Ok(found)
}

pub struct Channel {
    file: File,
    consumer: Vec<u16>,
    disturbed: bool,
}

impl Channel {
    pub fn open(path: &Path) -> io::Result<Channel> {
        Ok(Channel { file: OpenOptions::new().read(true).write(true).open(path)?, consumer: Vec::new(), disturbed: false })
    }

    pub fn raw_fd(&self) -> std::os::fd::RawFd {
        self.file.as_raw_fd()
    }

    fn keep(&mut self, report: &[u8]) {
        match launch::consumer_event(report) {
            Some(Consumer::Usage(usage)) => self.consumer.push(usage),
            Some(Consumer::Key { slot: FN_KEY, down: false }) => self.disturbed = true,
            Some(Consumer::Key { .. }) | None => {}
        }
    }

    pub fn disturbed(&mut self) -> bool {
        std::mem::take(&mut self.disturbed)
    }

    pub fn drain(&mut self) -> io::Result<()> {
        let mut buffer = [0u8; PACKET + 1];
        while self.wait(Duration::ZERO)? {
            let read = self.file.read(&mut buffer)?;
            if read == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            self.keep(&buffer[..read]);
        }
        Ok(())
    }

    pub fn pressed(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.consumer)
    }

    fn wait(&self, left: Duration) -> io::Result<bool> {
        let mut poll = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let millis = left.as_millis().min(i32::MAX as u128) as i32;
        let ready = unsafe { libc::poll(&mut poll, 1, millis) };
        if ready < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(ready > 0)
    }

    pub fn exchange(&mut self, request: &[u8; PACKET]) -> io::Result<Vec<u8>> {
        self.file.write_all(request)?;
        let sent = Instant::now();
        let deadline = sent + REPLY_TIMEOUT;
        let mut misses = 0;
        let mut buffer = [0u8; PACKET + 1];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || !self.wait(left)? {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            let read = self.file.read(&mut buffer)?;
            if read == 0 {
                continue;
            }
            if buffer[0] != REPORT_ID {
                self.keep(&buffer[..read]);
                continue;
            }
            if buffer.get(3) != request.get(3) {
                misses += 1;
                if misses >= ECHO_MISSES {
                    return Err(io::Error::from(io::ErrorKind::InvalidData));
                }
                continue;
            }
            self.disturbed |= sent.elapsed() >= SLOW_REPLY;
            return Ok(buffer[..read].to_vec());
        }
    }
}

pub fn launch_path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("evkbd/launch"))
}

pub fn applied_path() -> Option<PathBuf> {
    Some(state_path()?.with_file_name("keys.applied"))
}

pub fn keys_path() -> Option<PathBuf> {
    Some(launch_path()?.with_file_name("keys"))
}

pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()).map(|dir| Path::new(&dir).join(SOCKET))
}

pub fn state_path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_STATE_HOME").filter(|dir| !dir.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&std::env::var_os("HOME")?).join(".local/state"),
    };
    Some(base.join("evkbd/color"))
}

impl Channel {
    pub fn keep_alive(&mut self) -> io::Result<()> {
        self.exchange(&proto::stream_request(SPARE_LIGHT * 3, &[0])).map(|_| ())
    }

    pub fn read(&mut self, command: Command, total: usize) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(total);
        for (offset, length) in proto::chunks(total) {
            let answer = self.exchange(&proto::read_request(command, length, offset))?;
            let reply = proto::reply(&answer).filter(|reply| !reply.failed()).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
            out.extend_from_slice(&reply.data[..usize::from(length).min(reply.data.len())]);
        }
        Ok(out)
    }

    pub fn write(&mut self, command: proto::Write, data: &[u8]) -> io::Result<()> {
        for (offset, length) in proto::chunks(data.len()) {
            let start = usize::from(offset);
            let answer = self.exchange(&proto::write_request(command, offset, &data[start..start + usize::from(length)]))?;
            if proto::reply(&answer).is_none_or(|reply| reply.failed()) {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
        }
        Ok(())
    }

    pub fn signal(&mut self, command: Command) -> io::Result<()> {
        let answer = self.exchange(&proto::read_request(command, 0, 0))?;
        match proto::reply(&answer) {
            Some(reply) if !reply.failed() => Ok(()),
            _ => Err(io::Error::from(io::ErrorKind::InvalidData)),
        }
    }

    pub fn session(&mut self, command: proto::Write, data: &[u8]) -> io::Result<()> {
        self.signal(Command::Begin)?;
        let written = self.read(Command::Info, evkbd_core::record::INFO).and_then(|_| self.write(command, data));
        std::thread::sleep(Duration::from_millis(10));
        let closed = self.signal(Command::End);
        written?;
        closed
    }

    pub fn stream(&mut self, frame: &evkbd_core::light::Frame) -> io::Result<()> {
        for packet in proto::stream_frame(&frame.0) {
            let reply = self.exchange(&packet)?;
            if proto::reply(&reply).is_some_and(|reply| reply.failed()) {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
        }
        Ok(())
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_consumer_codes_are_kept_and_a_released_fn_asks_for_the_frame_again() {
        let mut channel = Channel { file: File::open("/dev/null").unwrap(), consumer: Vec::new(), disturbed: false };
        channel.keep(&[3, 0x0d, 0x05]);
        channel.keep(&[3, 0x0d, 0x06]);
        assert!(channel.pressed().is_empty());
        assert!(!channel.disturbed());
        channel.keep(&[3, FN_KEY, 0x05]);
        assert!(!channel.disturbed());
        channel.keep(&[3, FN_KEY, 0x06]);
        assert!(channel.disturbed());
        assert!(!channel.disturbed());
        channel.keep(&[3, 0x8a, 0x01]);
        channel.keep(&[3, 0x80, 0x05]);
        assert_eq!(channel.pressed(), [0x018a, 0x0580]);
    }

    #[test]
    fn only_the_mk130r_hid_id_is_ours() {
        assert!(ours("DRIVER=hid-generic\nHID_ID=0003:0000320F:0000505B\nHID_NAME=Evision RGB Keyboard"));
        assert!(!ours("HID_ID=0003:0000320F:00005055"));
        assert!(!ours("HID_ID=0003:0000046D:0000C548"));
    }
}
