use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const SLOTS: usize = 170;
pub const TABLE: usize = SLOTS * 3;
const MACRO_MAGIC: u16 = 0x55aa;
const MACRO_HEADER: usize = 16;
const DEFAULT_GAP_MS: u16 = 10;
const NAME_LIMIT: usize = 32;
const STEP_LIMIT: usize = 512;
pub const TEXT_BASE: u16 = 0x0580;
pub const TEXT_LIMIT: u16 = 0x0080;
const TEXT_LENGTH: usize = 2048;

pub const FACTORY: [u8; TABLE] = [
    0x20, 0x00, 0x29, 0x20, 0x00, 0x35, 0x20, 0x00, 0x2b, 0x20, 0x00, 0x39, 0x20, 0x02, 0x00, 0x20, 0x01, 0x00, 0x20, 0x00, 0x53, 0xd0, 0xa2, 0x01, 0x20, 0x00,
    0x3a, 0x20, 0x00, 0x1e, 0x20, 0x00, 0x14, 0x20, 0x00, 0x04, 0x20, 0x00, 0x64, 0x20, 0x08, 0x00, 0x20, 0x00, 0x54, 0xd0, 0xa2, 0x02, 0x20, 0x00, 0x3b, 0x20,
    0x00, 0x1f, 0x20, 0x00, 0x1a, 0x20, 0x00, 0x16, 0x20, 0x00, 0x1d, 0x20, 0x04, 0x00, 0x20, 0x00, 0x55, 0xd0, 0xa2, 0x03, 0x20, 0x00, 0x3c, 0x20, 0x00, 0x20,
    0x20, 0x00, 0x08, 0x20, 0x00, 0x07, 0x20, 0x00, 0x1b, 0x20, 0x00, 0x91, 0x20, 0x00, 0x56, 0xd0, 0xa2, 0x04, 0x20, 0x00, 0x3d, 0x20, 0x00, 0x21, 0x20, 0x00,
    0x15, 0x20, 0x00, 0x09, 0x20, 0x00, 0x06, 0x20, 0x00, 0x8b, 0x20, 0x00, 0x5f, 0xd0, 0xa2, 0x05, 0x20, 0x00, 0x3e, 0x20, 0x00, 0x22, 0x20, 0x00, 0x17, 0x20,
    0x00, 0x0a, 0x20, 0x00, 0x19, 0x20, 0x00, 0x2c, 0x20, 0x00, 0x60, 0xd0, 0xa2, 0x06, 0x20, 0x00, 0x3f, 0x20, 0x00, 0x23, 0x20, 0x00, 0x1c, 0x20, 0x00, 0x0b,
    0x20, 0x00, 0x05, 0x20, 0x00, 0x8a, 0x20, 0x00, 0x61, 0xd0, 0xa2, 0x07, 0x20, 0x00, 0x40, 0x20, 0x00, 0x24, 0x20, 0x00, 0x18, 0x20, 0x00, 0x0d, 0x20, 0x00,
    0x11, 0x20, 0x00, 0x88, 0x20, 0x00, 0x5c, 0xd0, 0xa2, 0x08, 0x20, 0x00, 0x41, 0x20, 0x00, 0x25, 0x20, 0x00, 0x0c, 0x20, 0x00, 0x0e, 0x20, 0x00, 0x10, 0x20,
    0x00, 0x90, 0x20, 0x00, 0x5d, 0x20, 0x00, 0x00, 0x20, 0x00, 0x42, 0x20, 0x00, 0x26, 0x20, 0x00, 0x12, 0x20, 0x00, 0x0f, 0x20, 0x00, 0x36, 0x20, 0x40, 0x00,
    0x20, 0x00, 0x5e, 0x20, 0x00, 0x00, 0x20, 0x00, 0x43, 0x20, 0x00, 0x27, 0x20, 0x00, 0x13, 0x20, 0x00, 0x33, 0x20, 0x00, 0x37, 0xa0, 0x01, 0x00, 0x20, 0x00,
    0x57, 0x30, 0xea, 0x00, 0x20, 0x00, 0x44, 0x20, 0x00, 0x2d, 0x20, 0x00, 0x2f, 0x20, 0x00, 0x34, 0x20, 0x00, 0x38, 0x20, 0x00, 0x65, 0x20, 0x00, 0x5a, 0x30,
    0x83, 0x01, 0x20, 0x00, 0x45, 0x20, 0x00, 0x2e, 0x20, 0x00, 0x30, 0x20, 0x00, 0x32, 0x20, 0x00, 0x87, 0x20, 0x10, 0x00, 0x20, 0x00, 0x5b, 0x30, 0xcd, 0x00,
    0x20, 0x00, 0x46, 0x20, 0x00, 0x2a, 0x20, 0x00, 0x31, 0x20, 0x00, 0x28, 0x20, 0x20, 0x00, 0x20, 0x00, 0x50, 0x20, 0x00, 0x62, 0x30, 0xe9, 0x00, 0x20, 0x00,
    0x47, 0x20, 0x00, 0x49, 0x20, 0x00, 0x4c, 0x20, 0x00, 0x4b, 0x20, 0x00, 0x52, 0x20, 0x00, 0x51, 0x20, 0x00, 0x63, 0x20, 0x00, 0x89, 0x20, 0x00, 0x48, 0x20,
    0x00, 0x4a, 0x20, 0x00, 0x4d, 0x20, 0x00, 0x4e, 0x20, 0x00, 0x59, 0x20, 0x00, 0x4f, 0x20, 0x00, 0x58, 0x20, 0x00, 0x85, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Key(u8),
    Modifier(u8),
    Consumer(u16),
    System(u8),
    Mouse(u8),
    Macro { index: u8, mode: Playback },
    Disabled,
    Fn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Playback {
    Once,
    WhileHeld,
    Times(u8),
}

impl Action {
    pub fn encode(self) -> [u8; 3] {
        match self {
            Action::Key(usage) => [0x20, 0x00, usage],
            Action::Modifier(mask) => [0x20, mask, 0x00],
            Action::Consumer(usage) => {
                let [low, high] = usage.to_le_bytes();
                [0x30, low, high]
            }
            Action::System(mask) => [0x40, mask, 0x00],
            Action::Mouse(mask) => [0x10, mask, 0x00],
            Action::Macro { index, mode: Playback::Once } => [0x70, index, 0x00],
            Action::Macro { index, mode: Playback::WhileHeld } => [0x70, index, 0x01],
            Action::Macro { index, mode: Playback::Times(count) } => [0x71, index, count],
            Action::Disabled => [0xa0, 0x00, 0x00],
            Action::Fn => [0xa0, 0x01, 0x00],
        }
    }
}

const NAMED: &[(&str, Action)] = &[
    ("enter", Action::Key(0x28)),
    ("esc", Action::Key(0x29)),
    ("backspace", Action::Key(0x2a)),
    ("tab", Action::Key(0x2b)),
    ("space", Action::Key(0x2c)),
    ("minus", Action::Key(0x2d)),
    ("equal", Action::Key(0x2e)),
    ("lbracket", Action::Key(0x2f)),
    ("rbracket", Action::Key(0x30)),
    ("backslash", Action::Key(0x31)),
    ("semicolon", Action::Key(0x33)),
    ("quote", Action::Key(0x34)),
    ("grave", Action::Key(0x35)),
    ("comma", Action::Key(0x36)),
    ("dot", Action::Key(0x37)),
    ("slash", Action::Key(0x38)),
    ("caps", Action::Key(0x39)),
    ("printscreen", Action::Key(0x46)),
    ("scrolllock", Action::Key(0x47)),
    ("pause", Action::Key(0x48)),
    ("insert", Action::Key(0x49)),
    ("home", Action::Key(0x4a)),
    ("pageup", Action::Key(0x4b)),
    ("delete", Action::Key(0x4c)),
    ("end", Action::Key(0x4d)),
    ("pagedown", Action::Key(0x4e)),
    ("right", Action::Key(0x4f)),
    ("left", Action::Key(0x50)),
    ("down", Action::Key(0x51)),
    ("up", Action::Key(0x52)),
    ("menu", Action::Key(0x65)),
    ("lctrl", Action::Modifier(0x01)),
    ("lshift", Action::Modifier(0x02)),
    ("lalt", Action::Modifier(0x04)),
    ("lwin", Action::Modifier(0x08)),
    ("rctrl", Action::Modifier(0x10)),
    ("rshift", Action::Modifier(0x20)),
    ("ralt", Action::Modifier(0x40)),
    ("rwin", Action::Modifier(0x80)),
    ("mute", Action::Consumer(0x00e2)),
    ("volumeup", Action::Consumer(0x00e9)),
    ("volumedown", Action::Consumer(0x00ea)),
    ("play", Action::Consumer(0x00cd)),
    ("next", Action::Consumer(0x00b5)),
    ("previous", Action::Consumer(0x00b6)),
    ("stop", Action::Consumer(0x00b7)),
    ("mail", Action::Consumer(0x018a)),
    ("calculator", Action::Consumer(0x0192)),
    ("computer", Action::Consumer(0x0194)),
    ("browser", Action::Consumer(0x0196)),
    ("player", Action::Consumer(0x0183)),
    ("search", Action::Consumer(0x0221)),
    ("homepage", Action::Consumer(0x0223)),
    ("power", Action::System(0x01)),
    ("sleep", Action::System(0x02)),
    ("wake", Action::System(0x04)),
    ("mouseleft", Action::Mouse(0x01)),
    ("mouseright", Action::Mouse(0x02)),
    ("mousemiddle", Action::Mouse(0x04)),
    ("mouseback", Action::Mouse(0x08)),
    ("mouseforward", Action::Mouse(0x10)),
    ("disabled", Action::Disabled),
];

pub fn named(name: &str) -> Option<Action> {
    if let Some(rest) = name.strip_prefix('f')
        && let Ok(number) = rest.parse::<u8>()
    {
        return match number {
            1..=12 => Some(Action::Key(0x3a + number - 1)),
            13..=24 => Some(Action::Key(0x68 + number - 13)),
            _ => None,
        };
    }
    if name.len() == 1 {
        let byte = name.as_bytes()[0];
        return match byte {
            b'a'..=b'z' => Some(Action::Key(0x04 + byte - b'a')),
            b'1'..=b'9' => Some(Action::Key(0x1e + byte - b'1')),
            b'0' => Some(Action::Key(0x27)),
            _ => None,
        };
    }
    NAMED.iter().find(|(known, _)| *known == name).map(|(_, action)| *action)
}

pub fn name_of(action: Action) -> Option<String> {
    match action {
        Action::Key(usage @ 0x04..=0x1d) => Some(((b'a' + usage - 0x04) as char).to_string()),
        Action::Key(usage @ 0x1e..=0x26) => Some(((b'1' + usage - 0x1e) as char).to_string()),
        Action::Key(0x27) => Some("0".to_string()),
        Action::Key(usage @ 0x3a..=0x45) => Some(alloc::format!("f{}", usage - 0x3a + 1)),
        Action::Key(usage @ 0x68..=0x73) => Some(alloc::format!("f{}", usage - 0x68 + 13)),
        Action::Fn => Some("fn".to_string()),
        other => NAMED.iter().find(|(_, known)| *known == other).map(|(name, _)| name.to_string()),
    }
}

pub fn slot_of(physical: &str) -> Option<u8> {
    let wanted = if physical == "fn" { Action::Fn } else { named(physical)? };
    crate::layout::KEYS.iter().map(|key| key.led).find(|&slot| {
        let at = usize::from(slot) * 3;
        FACTORY[at..at + 3] == wanted.encode()
    })
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Macro {
    pub name: String,
    pub events: Vec<[u8; 4]>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Layout {
    pub remaps: Vec<(u8, Action)>,
    pub macros: Vec<Macro>,
    pub texts: Vec<(String, String)>,
}

fn unescape(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            if c.is_control() {
                return None;
            }
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            'n' => '\n',
            't' => '\t',
            '\\' => '\\',
            _ => return None,
        });
    }
    (!out.is_empty() && out.chars().count() <= TEXT_LENGTH).then_some(out)
}

fn name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME_LIMIT && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Broken {
    Line(usize),
    Key(usize),
    Action(usize),
    Fn(usize),
    Macro(usize),
    Step(usize),
    Twice(usize),
    Text(usize),
    Full,
}

fn event(step: &str, number: usize) -> Result<[u8; 2], Broken> {
    let name = step.strip_prefix(['+', '-']).unwrap_or(step);
    match named(name).ok_or(Broken::Step(number))? {
        Action::Key(usage) => Ok([0x0a, usage]),
        Action::Modifier(mask) => Ok([0x09, mask]),
        Action::Mouse(mask) => Ok([0x01, mask]),
        _ => Err(Broken::Step(number)),
    }
}

fn steps(words: &[&str], number: usize) -> Result<Vec<[u8; 4]>, Broken> {
    let mut events: Vec<[u8; 4]> = Vec::new();
    for word in words {
        if let Some(millis) = word.strip_suffix("ms") {
            let extra: u16 = millis.parse().map_err(|_| Broken::Step(number))?;
            let last = events.last_mut().ok_or(Broken::Step(number))?;
            let delay = u16::from_le_bytes([last[0], last[1]]).saturating_add(extra);
            last[..2].copy_from_slice(&delay.to_le_bytes());
            continue;
        }
        let [kind, code] = event(word, number)?;
        let gap = DEFAULT_GAP_MS.to_le_bytes();
        let press = !word.starts_with('-');
        let release = !word.starts_with('+');
        if press {
            events.push([gap[0], gap[1], kind | 0x80, code]);
        }
        if release {
            events.push([gap[0], gap[1], kind, code]);
        }
        if events.len() > STEP_LIMIT {
            return Err(Broken::Step(number));
        }
    }
    if events.is_empty() {
        return Err(Broken::Macro(number));
    }
    Ok(events)
}

impl Broken {
    pub fn line(&self) -> Option<usize> {
        match *self {
            Broken::Line(line)
            | Broken::Key(line)
            | Broken::Action(line)
            | Broken::Fn(line)
            | Broken::Macro(line)
            | Broken::Step(line)
            | Broken::Twice(line)
            | Broken::Text(line) => Some(line),
            Broken::Full => None,
        }
    }
}

pub fn differs(table: &[u8]) -> usize {
    (0..SLOTS).filter(|slot| table.get(slot * 3..slot * 3 + 3) != FACTORY.get(slot * 3..slot * 3 + 3)).count()
}

impl Layout {
    pub fn parse(text: &str) -> Result<Layout, Broken> {
        let mut layout = Layout::default();
        let mut pending: Vec<(usize, u8, String, Playback)> = Vec::new();
        let mut typed: Vec<(usize, u8, String)> = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            if let Some(rest) = line.trim_start().strip_prefix("text ") {
                let (name, raw) = rest.split_once(' ').ok_or(Broken::Text(number))?;
                if !name_ok(name) || layout.texts.iter().any(|(known, _)| known == name) {
                    return Err(Broken::Text(number));
                }
                let value = unescape(raw).ok_or(Broken::Text(number))?;
                layout.texts.push((name.to_string(), value));
                continue;
            }
            let words: Vec<&str> = line.split_ascii_whitespace().collect();
            match words.as_slice() {
                [] => {}
                ["remap", key, rest @ ..] => {
                    let slot = slot_of(key).ok_or(Broken::Key(number))?;
                    if *key == "fn" {
                        return Err(Broken::Fn(number));
                    }
                    if layout.remaps.iter().any(|(known, _)| *known == slot)
                        || pending.iter().any(|(_, known, _, _)| *known == slot)
                        || typed.iter().any(|(_, known, _)| *known == slot)
                    {
                        return Err(Broken::Twice(number));
                    }
                    match rest {
                        ["text", name] => typed.push((number, slot, name.to_string())),
                        ["macro", name] => pending.push((number, slot, name.to_string(), Playback::Once)),
                        ["macro", name, "hold"] => pending.push((number, slot, name.to_string(), Playback::WhileHeld)),
                        ["macro", name, "times", count] => {
                            let count: u8 = count.parse().ok().filter(|&count| count > 0).ok_or(Broken::Action(number))?;
                            pending.push((number, slot, name.to_string(), Playback::Times(count)));
                        }
                        ["fn"] => return Err(Broken::Fn(number)),
                        [action] => layout.remaps.push((slot, named(action).ok_or(Broken::Action(number))?)),
                        _ => return Err(Broken::Line(number)),
                    }
                }
                ["macro", name, rest @ ..] => {
                    let valid = !name.is_empty()
                        && name.len() <= NAME_LIMIT
                        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
                    if !valid || layout.macros.iter().any(|known| known.name == *name) {
                        return Err(Broken::Macro(number));
                    }
                    layout.macros.push(Macro { name: name.to_string(), events: steps(rest, number)? });
                }
                _ => return Err(Broken::Line(number)),
            }
        }
        for (number, slot, name, mode) in pending {
            let index = layout.macros.iter().position(|known| known.name == name).ok_or(Broken::Macro(number))?;
            layout.remaps.push((slot, Action::Macro { index: index as u8, mode }));
        }
        if layout.texts.len() > usize::from(TEXT_LIMIT) {
            return Err(Broken::Full);
        }
        for (number, slot, name) in typed {
            let index = layout.texts.iter().position(|(known, _)| *known == name).ok_or(Broken::Text(number))?;
            layout.remaps.push((slot, Action::Consumer(TEXT_BASE + index as u16)));
        }
        Ok(layout)
    }

    pub fn text_for(&self, usage: u16) -> Option<&str> {
        let index = usage.checked_sub(TEXT_BASE).filter(|&index| index < TEXT_LIMIT)?;
        self.texts.get(usize::from(index)).map(|(_, text)| text.as_str())
    }

    pub fn table(&self) -> [u8; TABLE] {
        let mut table = FACTORY;
        for (slot, action) in &self.remaps {
            let at = usize::from(*slot) * 3;
            table[at..at + 3].copy_from_slice(&action.encode());
        }
        table
    }

    pub fn macro_blob(&self, capacity: usize) -> Result<Vec<u8>, Broken> {
        let count = self.macros.len();
        let events: usize = self.macros.iter().map(|known| known.events.len()).sum();
        let total = MACRO_HEADER + 6 * count + 4 * events;
        if total > capacity || total > usize::from(u16::MAX) {
            return Err(Broken::Full);
        }
        let mut blob = alloc::vec![0u8; MACRO_HEADER];
        blob[0..2].copy_from_slice(&MACRO_MAGIC.to_le_bytes());
        blob[2..4].copy_from_slice(&(total as u16).to_le_bytes());
        blob[4..6].copy_from_slice(&(count as u16).to_le_bytes());
        let mut offset = MACRO_HEADER + 2 * count;
        for known in &self.macros {
            blob.extend_from_slice(&(offset as u16).to_le_bytes());
            offset += 4 + 4 * known.events.len();
        }
        for known in &self.macros {
            blob.extend_from_slice(&(known.events.len() as u16).to_le_bytes());
            blob.extend_from_slice(&[0, 0]);
            for event in &known.events {
                blob.extend_from_slice(event);
            }
        }
        Ok(blob)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_physical_key_has_a_unique_name_that_finds_its_slot() {
        for key in &crate::layout::KEYS {
            let at = usize::from(key.led) * 3;
            let action = if FACTORY[at] == 0xa0 { Action::Fn } else { decode(&FACTORY[at..at + 3]) };
            let name = name_of(action).unwrap();
            assert_eq!(slot_of(&name), Some(key.led), "{name}");
        }
        assert_eq!((slot_of("caps"), slot_of("menu"), slot_of("fn"), slot_of("f1")), (Some(3), Some(93), Some(85), None));
    }

    fn decode(bytes: &[u8]) -> Action {
        match bytes {
            [0x20, 0x00, usage] => Action::Key(*usage),
            [0x20, mask, 0x00] => Action::Modifier(*mask),
            _ => panic!("{bytes:?}"),
        }
    }

    #[test]
    fn remaps_change_only_their_own_slots() {
        let layout = Layout::parse("remap caps esc\nremap menu mute\nremap rctrl disabled\n").unwrap();
        let table = layout.table();
        assert_eq!(&table[9..12], &[0x20, 0x00, 0x29]);
        assert_eq!(&table[93 * 3..93 * 3 + 3], &[0x30, 0xe2, 0x00]);
        assert_eq!(&table[101 * 3..101 * 3 + 3], &[0xa0, 0x00, 0x00]);
        let changed = (0..SLOTS).filter(|slot| table[slot * 3..slot * 3 + 3] != FACTORY[slot * 3..slot * 3 + 3]).count();
        assert_eq!(changed, 3);
        assert_eq!(&table[85 * 3..85 * 3 + 3], &[0xa0, 0x01, 0x00]);
    }

    #[test]
    fn the_fn_key_cannot_be_moved_and_mistakes_are_pointed_at_their_line() {
        assert_eq!(Layout::parse("remap fn esc"), Err(Broken::Fn(1)));
        assert_eq!(Layout::parse("remap caps fn"), Err(Broken::Fn(1)));
        assert_eq!(Layout::parse("remap f1 esc"), Err(Broken::Key(1)));
        assert_eq!(Layout::parse("\nremap caps rocket"), Err(Broken::Action(2)));
        assert_eq!(Layout::parse("remap caps esc\nremap caps tab"), Err(Broken::Twice(2)));
        assert_eq!(Layout::parse("remap caps macro nowhere"), Err(Broken::Macro(1)));
        assert_eq!(Layout::parse("rm -rf /"), Err(Broken::Line(1)));
    }

    #[test]
    fn a_macro_blob_has_the_header_offsets_and_events_the_vendor_app_writes() {
        let layout = Layout::parse("macro tap-a a\nremap menu macro tap-a\n").unwrap();
        let blob = layout.macro_blob(10240).unwrap();
        let mut wanted = alloc::vec![0xaa, 0x55, 0x1e, 0x00, 0x01, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        wanted.extend_from_slice(&[0x12, 0x00, 0x02, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x8a, 0x04, 0x0a, 0x00, 0x0a, 0x04]);
        assert_eq!(blob, wanted);
        assert_eq!(&layout.table()[93 * 3..93 * 3 + 3], &[0x70, 0x00, 0x00]);
    }

    #[test]
    fn macro_steps_hold_modifiers_wait_and_repeat() {
        let layout = Layout::parse("macro copy +lctrl c -lctrl\nmacro slow a 200ms b\nremap menu macro copy times 3\n").unwrap();
        assert_eq!(layout.macros[0].events, [[10, 0, 0x89, 0x01], [10, 0, 0x8a, 0x06], [10, 0, 0x0a, 0x06], [10, 0, 0x09, 0x01]]);
        assert_eq!(layout.macros[1].events[1], [210, 0, 0x0a, 0x04]);
        assert_eq!(&layout.table()[93 * 3..93 * 3 + 3], &[0x71, 0x00, 0x03]);
        let full = Layout::parse("macro big a").unwrap();
        assert_eq!(full.macro_blob(20), Err(Broken::Full));
    }

    #[test]
    fn text_macros_keep_their_exact_text_and_send_a_code_the_system_ignores() {
        let layout = Layout::parse("text greet Привет, мир!\\n\ntext path C:\\\\temp\nremap menu text greet\nremap rctrl text path\n").unwrap();
        assert_eq!(layout.texts[0], ("greet".into(), "Привет, мир!\n".into()));
        assert_eq!(layout.texts[1].1, "C:\\temp");
        let table = layout.table();
        assert_eq!(&table[93 * 3..93 * 3 + 3], &[0x30, 0x80, 0x05]);
        assert_eq!(&table[101 * 3..101 * 3 + 3], &[0x30, 0x81, 0x05]);
        assert_eq!(layout.text_for(0x0580), Some("Привет, мир!\n"));
        assert_eq!(layout.text_for(0x0582), None);
        assert_eq!(layout.text_for(0x0500), None);
        assert_eq!(layout.text_for(0x018a), None);
        assert_eq!(Layout::parse("text bad \\q"), Err(Broken::Text(1)));
        assert_eq!(Layout::parse("text greet hi\ntext greet ho"), Err(Broken::Text(2)));
        assert_eq!(Layout::parse("remap menu text nowhere"), Err(Broken::Text(1)));
    }

    #[test]
    fn no_text_code_can_be_taken_for_a_key_the_board_echoes() {
        for index in 0..TEXT_LIMIT {
            let [low, high] = (TEXT_BASE + index).to_le_bytes();
            assert_eq!(crate::launch::consumer_event(&[3, low, high]), Some(crate::launch::Consumer::Usage(TEXT_BASE + index)));
        }
    }
}
