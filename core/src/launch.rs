use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const CONSUMER_REPORT: u8 = 0x03;
pub const MAIL: u16 = 0x018a;
const KEY_DOWN: u8 = 0x05;
const KEY_UP: u8 = 0x06;
const MATRIX_SLOTS: u8 = 0x80;
const HASH: usize = 64;
const NAME_LIMIT: usize = 32;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Program {
    pub name: String,
    pub sha256: String,
    pub path: String,
    pub args: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Binding {
    pub usage: u16,
    pub program: usize,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Launchers {
    pub programs: Vec<Program>,
    bindings: Vec<(u16, String)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Broken {
    Line(usize),
    Name(usize),
    Hash(usize),
    Path(usize),
    Argument(usize),
    Usage(usize),
    Twice(usize),
}

pub fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME_LIMIT && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub fn path_ok(path: &str) -> bool {
    path.starts_with('/') && !path.contains("/../") && !path.ends_with("/..") && word_ok(path)
}

fn word_ok(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| !c.is_whitespace() && !c.is_control())
}

fn hash_ok(hash: &str) -> bool {
    hash.len() == HASH && hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl Launchers {
    pub fn parse(text: &str) -> Result<Launchers, Broken> {
        let mut found = Launchers::default();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let mut words = line.split_ascii_whitespace();
            match words.next() {
                None => {}
                Some("program") => {
                    let name = words.next().filter(|name| name_ok(name)).ok_or(Broken::Name(number))?;
                    let sha256 = words.next().filter(|hash| hash_ok(hash)).ok_or(Broken::Hash(number))?;
                    let path = words.next().filter(|path| path_ok(path)).ok_or(Broken::Path(number))?;
                    let args: Vec<String> = words.map(ToString::to_string).collect();
                    if args.iter().any(|arg| !word_ok(arg)) {
                        return Err(Broken::Argument(number));
                    }
                    if found.programs.iter().any(|program| program.name == name) {
                        return Err(Broken::Twice(number));
                    }
                    found.programs.push(Program { name: name.to_string(), sha256: sha256.to_string(), path: path.to_string(), args });
                }
                Some("bind") => {
                    let usage = words.next().and_then(|text| u16::from_str_radix(text, 16).ok()).ok_or(Broken::Usage(number))?;
                    let name = words.next().filter(|name| name_ok(name)).ok_or(Broken::Name(number))?;
                    if words.next().is_some() {
                        return Err(Broken::Line(number));
                    }
                    if found.bindings.iter().any(|(known, _)| *known == usage) {
                        return Err(Broken::Twice(number));
                    }
                    found.bindings.push((usage, name.to_string()));
                }
                Some(_) => return Err(Broken::Line(number)),
            }
        }
        Ok(found)
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for program in &self.programs {
            out.push_str("program ");
            out.push_str(&program.name);
            out.push(' ');
            out.push_str(&program.sha256);
            out.push(' ');
            out.push_str(&program.path);
            for arg in &program.args {
                out.push(' ');
                out.push_str(arg);
            }
            out.push('\n');
        }
        for (usage, name) in &self.bindings {
            out.push_str(&alloc::format!("bind {usage:04x} {name}\n"));
        }
        out
    }

    pub fn trust(&mut self, program: Program) {
        match self.programs.iter_mut().find(|known| known.name == program.name) {
            Some(known) => *known = program,
            None => self.programs.push(program),
        }
    }

    pub fn bind(&mut self, usage: u16, name: &str) -> bool {
        if !self.programs.iter().any(|program| program.name == name) {
            return false;
        }
        self.bindings.retain(|(known, _)| *known != usage);
        self.bindings.push((usage, name.to_string()));
        true
    }

    pub fn forget(&mut self, name: &str) -> bool {
        let before = self.programs.len();
        self.programs.retain(|program| program.name != name);
        self.bindings.retain(|(_, bound)| bound != name);
        before != self.programs.len()
    }

    pub fn bindings(&self) -> impl Iterator<Item = (u16, &str)> {
        self.bindings.iter().map(|(usage, name)| (*usage, name.as_str()))
    }

    pub fn for_usage(&self, usage: u16) -> Option<&Program> {
        let (_, name) = self.bindings.iter().find(|(known, _)| *known == usage)?;
        self.programs.iter().find(|program| &program.name == name)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Consumer {
    Usage(u16),
    Key { slot: u8, down: bool },
}

pub fn consumer_event(report: &[u8]) -> Option<Consumer> {
    match *report {
        [CONSUMER_REPORT, slot, edge @ (KEY_DOWN | KEY_UP), ..] if slot < MATRIX_SLOTS => Some(Consumer::Key { slot, down: edge == KEY_DOWN }),
        [CONSUMER_REPORT, low, high, ..] => Some(u16::from_le_bytes([low, high])).filter(|&usage| usage != 0).map(Consumer::Usage),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    const NAUTILUS: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn programs_and_bindings_round_trip_through_the_file() {
        let mut launchers = Launchers::default();
        launchers.trust(Program { name: "files".into(), sha256: NAUTILUS.into(), path: "/usr/bin/nautilus".into(), args: vec!["--new-window".into()] });
        assert!(launchers.bind(MAIL, "files"));
        assert!(!launchers.bind(0x0192, "calculator"));
        let text = launchers.render();
        assert_eq!(text, alloc::format!("program files {NAUTILUS} /usr/bin/nautilus --new-window\nbind 018a files\n"));
        let parsed = Launchers::parse(&text).unwrap();
        assert_eq!(parsed, launchers);
        assert_eq!(parsed.for_usage(MAIL).map(|program| program.path.as_str()), Some("/usr/bin/nautilus"));
        assert_eq!(parsed.for_usage(0x0192), None);
    }

    #[test]
    fn nothing_but_plain_absolute_paths_names_and_hashes_gets_in() {
        let line = |text: &str| Launchers::parse(text);
        assert_eq!(line(&alloc::format!("program files {NAUTILUS} nautilus")), Err(Broken::Path(1)));
        assert_eq!(line(&alloc::format!("program files {NAUTILUS} /usr/../tmp/x")), Err(Broken::Path(1)));
        assert_eq!(line(&alloc::format!("program Files {NAUTILUS} /usr/bin/nautilus")), Err(Broken::Name(1)));
        assert_eq!(line("program files abc /usr/bin/nautilus"), Err(Broken::Hash(1)));
        assert_eq!(line(&alloc::format!("program files {NAUTILUS} /usr/bin/nautilus\nprogram files {NAUTILUS} /usr/bin/thunar")), Err(Broken::Twice(2)));
        assert_eq!(line("bind zz files"), Err(Broken::Usage(1)));
        assert_eq!(line("bind 018a files extra"), Err(Broken::Line(1)));
        assert_eq!(line("sh -c rm"), Err(Broken::Line(1)));
        assert!(!path_ok("/usr/bin/a b") && path_ok("/usr/bin/nautilus"));
    }

    #[test]
    fn forgetting_a_program_drops_its_bindings_and_only_consumer_reports_count() {
        let mut launchers = Launchers::parse(&alloc::format!("program files {NAUTILUS} /usr/bin/nautilus\nbind 018a files\n")).unwrap();
        assert!(launchers.forget("files"));
        assert_eq!(launchers.bindings().count(), 0);
        assert_eq!(consumer_event(&[3, 0x8a, 0x01]), Some(Consumer::Usage(MAIL)));
        assert_eq!(consumer_event(&[3, 0, 0]), None);
        assert_eq!(consumer_event(&[1, 0x8a, 0x01]), None);
        assert_eq!(consumer_event(&[3, 0x8a]), None);
    }

    #[test]
    fn the_keys_the_board_echoes_while_streamed_are_told_apart_from_real_consumer_codes() {
        assert_eq!(consumer_event(&[3, 0x55, 0x05]), Some(Consumer::Key { slot: 0x55, down: true }));
        assert_eq!(consumer_event(&[3, 0x55, 0x06]), Some(Consumer::Key { slot: 0x55, down: false }));
        assert_eq!(consumer_event(&[3, 0x00, 0x05]), Some(Consumer::Key { slot: 0, down: true }));
        assert_eq!(consumer_event(&[3, 0x7f, 0x06]), Some(Consumer::Key { slot: 0x7f, down: false }));
        assert_eq!(consumer_event(&[3, 0x80, 0x05]), Some(Consumer::Usage(0x0580)));
        assert_eq!(consumer_event(&[3, 0xe9, 0x00]), Some(Consumer::Usage(0x00e9)));
    }
}
