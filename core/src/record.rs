pub const INFO: usize = 34;
pub const PROFILE: usize = 0x40;
pub const PROFILES: u8 = 3;
pub const FIRST_PROFILE: usize = 0x01;
const MODE: usize = 0x00;
const BRIGHTNESS: usize = 0x01;
const SPEED: usize = 0x02;
const DIRECTION: usize = 0x03;
const RANDOM: usize = 0x04;
const COLOR: usize = 0x05;
const PRESET: usize = 0x11;
const MAGIC: [u8; 2] = [0xaa, 0x55];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Info {
    pub slots: u8,
    pub macro_blocks: u8,
    pub raw: [u8; INFO],
}

impl Info {
    pub fn macro_bytes(&self) -> usize {
        usize::from(self.macro_blocks) * 128
    }
}

pub fn info(bytes: &[u8]) -> Option<Info> {
    let raw: [u8; INFO] = bytes.get(..INFO)?.try_into().ok()?;
    (raw[..2] == MAGIC).then_some(Info { slots: raw[5], macro_blocks: raw[6], raw })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Builtin(u8),
    Custom,
    Host,
    Unknown(u8),
}

impl Mode {
    pub fn from_wire(value: u8) -> Mode {
        match value {
            0x01..=0x12 => Mode::Builtin(value),
            0x14 => Mode::Custom,
            0xfe => Mode::Host,
            other => Mode::Unknown(other),
        }
    }
}

pub fn active(config: &[u8]) -> u8 {
    config.first().copied().filter(|&number| number < PROFILES).unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile {
    pub number: u8,
    pub mode: Mode,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
    pub random: bool,
    pub color: [u8; 3],
    pub preset: u8,
}

pub const PRESETS: [[u8; 3]; 4] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255]];

impl Profile {
    pub fn visible_color(&self) -> Option<[u8; 3]> {
        match self.mode {
            Mode::Builtin(0x11) => PRESETS.get(usize::from(self.preset)).copied(),
            Mode::Builtin(_) if !self.random => Some(self.color),
            _ => None,
        }
    }
}

pub fn profile(config: &[u8], number: u8) -> Option<Profile> {
    let start = FIRST_PROFILE + usize::from(number) * PROFILE;
    let raw = config.get(start..start + PRESET + 1)?;
    Some(Profile {
        number,
        mode: Mode::from_wire(raw[MODE]),
        brightness: raw[BRIGHTNESS],
        speed: raw[SPEED],
        direction: raw[DIRECTION],
        random: raw[RANDOM] != 0,
        color: [raw[COLOR], raw[COLOR + 1], raw[COLOR + 2]],
        preset: raw[PRESET],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_info_gives_slots_and_macro_space() {
        let mut raw = [0u8; INFO];
        raw[..7].copy_from_slice(&[0xaa, 0x55, 0, 0, 0x0d, 0x80, 0x30]);
        let found = info(&raw).unwrap();
        assert_eq!((found.slots, found.macro_bytes()), (128, 6144));
        raw[0] = 0;
        assert_eq!(info(&raw), None);
    }

    #[test]
    fn the_saved_configuration_decodes_as_surmount_in_cyan_with_a_white_wave_in_profile_two() {
        let mut config = [0u8; 128];
        config[..0x15].copy_from_slice(&[0x14, 0x11, 0x0d, 0x03, 0x00, 0xff, 0x00, 0x00, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0, 0, 0x03, 0x00, 0xff]);
        config[0x40..0x4a].copy_from_slice(&[0x00, 0x01, 0x0d, 0x01, 0x00, 0xff, 0xff, 0xff, 0xff, 0x08]);
        config[0x54] = 0xff;
        assert_eq!(active(&config), 0);
        let first = profile(&config, 0).unwrap();
        assert_eq!((first.mode, first.brightness, first.speed, first.preset), (Mode::Builtin(0x11), 0x0d, 3, 3));
        assert_eq!(first.visible_color(), Some([0, 255, 255]));
        let second = profile(&config, 1).unwrap();
        assert_eq!((second.mode, second.color, second.random, second.preset), (Mode::Builtin(0x01), [0xff; 3], true, 0x00));
        assert_eq!(second.visible_color(), None);
        assert!(profile(&config, 2).is_none());
    }
}
