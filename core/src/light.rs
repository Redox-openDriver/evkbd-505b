use crate::layout::{KEYS, Key};
use crate::proto::FRAME;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(text: &str) -> Option<Rgb> {
        let text = text.strip_prefix('#').unwrap_or(text);
        if text.len() != 6 || !text.is_ascii() {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).ok();
        Some(Rgb(channel(0)?, channel(2)?, channel(4)?))
    }
}

fn linear(channel: u8) -> f32 {
    libm::powf(f32::from(channel) / 255.0, 2.2)
}

fn encode(value: f32) -> u8 {
    (libm::powf(value.clamp(0.0, 1.0), 1.0 / 2.2) * 255.0 + 0.5) as u8
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Linear(pub f32, pub f32, pub f32);

impl Linear {
    pub fn of(color: Rgb) -> Linear {
        Linear(linear(color.0), linear(color.1), linear(color.2))
    }

    pub fn rgb(self) -> Rgb {
        Rgb(encode(self.0), encode(self.1), encode(self.2))
    }

    pub fn scale(self, amount: f32) -> Linear {
        Linear(self.0 * amount, self.1 * amount, self.2 * amount)
    }

    pub fn mix(self, to: Linear, amount: f32) -> Linear {
        let amount = amount.clamp(0.0, 1.0);
        Linear(self.0 + (to.0 - self.0) * amount, self.1 + (to.1 - self.1) * amount, self.2 + (to.2 - self.2) * amount)
    }

    pub fn lift(self, amount: f32) -> Linear {
        self.mix(Linear(1.0, 1.0, 1.0), amount)
    }

    pub fn turn(self, degrees: f32) -> Linear {
        let angle = degrees.to_radians();
        let even = (1.0 - libm::cosf(angle)) / 3.0;
        let odd = libm::sinf(angle) / libm::sqrtf(3.0);
        let (same, back, ahead) = (libm::cosf(angle) + even, even - odd, even + odd);
        Linear(
            (same * self.0 + back * self.1 + ahead * self.2).max(0.0),
            (ahead * self.0 + same * self.1 + back * self.2).max(0.0),
            (back * self.0 + ahead * self.1 + same * self.2).max(0.0),
        )
    }
}

pub fn vivid(color: Rgb) -> Rgb {
    let high = color.0.max(color.1).max(color.2);
    let low = color.0.min(color.1).min(color.2);
    if high == 0 {
        return Rgb(255, 255, 255);
    }
    let saturation = f32::from(high - low) / f32::from(high);
    if saturation < 0.08 {
        return Rgb(255, 255, 255);
    }
    let wanted = (saturation * 1.6).clamp(0.55, 1.0);
    let stretch = |channel: u8| {
        let place = f32::from(channel - low) / f32::from(high - low);
        (255.0 * (1.0 - wanted * (1.0 - place)) + 0.5) as u8
    };
    Rgb(stretch(color.0), stretch(color.1), stretch(color.2))
}

pub fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    Linear::of(from).mix(Linear::of(to), amount).rgb()
}

pub(crate) fn smooth(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    value * value * (3.0 - 2.0 * value)
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frame(pub [u8; FRAME]);

impl Default for Frame {
    fn default() -> Frame {
        Frame([0; FRAME])
    }
}

impl Frame {
    pub fn set(&mut self, led: u8, color: Rgb) {
        let at = usize::from(led) * 3;
        if at + 3 <= FRAME {
            self.0[at..at + 3].copy_from_slice(&[color.0, color.1, color.2]);
        }
    }

    pub fn get(&self, led: u8) -> Rgb {
        let at = usize::from(led) * 3;
        Rgb(self.0[at], self.0[at + 1], self.0[at + 2])
    }

    pub fn fill(&mut self, color: Rgb) {
        for key in &KEYS {
            self.set(key.led, color);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spread {
    From { x: f32, y: f32 },
    Downward,
    Everywhere,
}

pub const FROM_SIX_AND_SEVEN: Spread = Spread::From { x: 7.0, y: 0.0 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Transition {
    pub to: Rgb,
    pub spread: Spread,
    pub speed: f32,
    pub edge: f32,
}

impl Transition {
    pub fn new(to: Rgb, spread: Spread) -> Transition {
        Transition { to, spread, speed: 8.0, edge: 2.5 }
    }

    fn distance(&self, key: &Key) -> f32 {
        let (x, y) = key.center();
        match self.spread {
            Spread::From { x: ox, y: oy } => libm::sqrtf((x - ox) * (x - ox) + (y - oy) * (y - oy)),
            Spread::Downward => y,
            Spread::Everywhere => 0.0,
        }
    }

    pub fn seconds(&self) -> f32 {
        let farthest = KEYS.iter().map(|key| self.distance(key)).fold(0.0, f32::max);
        (farthest + self.edge) / self.speed.max(0.01)
    }

    pub fn render(&self, base: &Frame, seconds: f32, frame: &mut Frame) {
        frame.fill(self.to);
        self.blend(base, seconds, frame);
    }

    pub fn blend(&self, base: &Frame, seconds: f32, frame: &mut Frame) {
        let front = seconds * self.speed;
        for key in &KEYS {
            let amount = smooth((front - self.distance(key)) / self.edge.max(0.01));
            frame.set(key.led, mix(base.get(key.led), frame.get(key.led), amount));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sweep {
    pub spread: Spread,
    pub speed: f32,
}

impl Default for Sweep {
    fn default() -> Sweep {
        let wave = Transition::new(Rgb::default(), FROM_SIX_AND_SEVEN);
        Sweep { spread: wave.spread, speed: wave.speed }
    }
}

impl Sweep {
    pub fn onto(self, color: Rgb) -> Transition {
        Transition { speed: self.speed, ..Transition::new(color, self.spread) }
    }
}

pub fn filled(color: Rgb) -> Frame {
    let mut frame = Frame::default();
    frame.fill(color);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_and_mix_in_linear_light() {
        assert_eq!(Rgb::parse("#ff8000"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::parse("ff80"), None);
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(255, 255, 255), 0.0), Rgb(0, 0, 0));
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(255, 255, 255), 1.0), Rgb(255, 255, 255));
        assert_eq!(mix(Rgb(0, 0, 0), Rgb(255, 255, 255), 0.5).0, 186);
    }

    #[test]
    fn a_screen_colour_becomes_a_full_bright_one_of_the_same_hue_for_the_keys() {
        let soft_pink = vivid(Rgb(0xf4, 0x9a, 0xc1));
        assert_eq!(soft_pink.0, 255);
        assert!((95..=115).contains(&soft_pink.1) && (160..=180).contains(&soft_pink.2), "{soft_pink:?}");
        assert_eq!(vivid(Rgb(0x4e, 0x20, 0x38)).0, 255);
        assert_eq!(vivid(Rgb(255, 0, 0)), Rgb(255, 0, 0));
        assert_eq!(vivid(Rgb(0x10, 0x10, 0x11)), Rgb(255, 255, 255));
        assert_eq!(vivid(Rgb(0, 0, 0)), Rgb(255, 255, 255));
        let lilac = vivid(Rgb(0xc4, 0xa5, 0xf2));
        assert!(lilac.2 == 255 && lilac.1 < lilac.0 && lilac.0 < 255);
    }

    #[test]
    fn turning_keeps_grey_grey_and_moves_pink_towards_coral_or_lilac() {
        let grey = Linear::of(Rgb(128, 128, 128));
        assert_eq!(grey.turn(40.0).rgb(), Rgb(128, 128, 128));
        let pink = Linear::of(Rgb(0xff, 0x6f, 0xae));
        assert_eq!(pink.turn(0.0).rgb(), Rgb(0xff, 0x6f, 0xae));
        let (warm, cool) = (pink.turn(15.0).rgb(), pink.turn(-15.0).rgb());
        assert!(warm.2 < 0xae && warm.1 > 0x6f);
        assert!(cool.2 > 0xae && cool.1 < 0x6f);
        assert_eq!(pink.lift(1.0).rgb(), Rgb(255, 255, 255));
        assert_eq!(pink.scale(0.0).rgb(), Rgb(0, 0, 0));
    }

    #[test]
    fn the_wave_from_six_and_seven_reaches_the_top_middle_first_and_the_far_corners_last() {
        let wave = Transition { speed: 12.0, ..Transition::new(Rgb(255, 0, 0), FROM_SIX_AND_SEVEN) };
        let base = filled(Rgb(0, 0, 0));
        let mut frame = Frame::default();
        wave.render(&base, 0.2, &mut frame);
        assert!(frame.get(49).0 > 200 && frame.get(57).0 > 200);
        assert_eq!(frame.get(5), Rgb(0, 0, 0));
        assert_eq!(frame.get(85), Rgb(0, 0, 0));
        wave.render(&base, wave.seconds(), &mut frame);
        assert!(KEYS.iter().all(|key| frame.get(key.led) == Rgb(255, 0, 0)));
    }

    #[test]
    fn a_new_wave_starts_from_whatever_each_key_shows_now() {
        let mut base = filled(Rgb(0, 0, 255));
        base.set(49, Rgb(255, 255, 255));
        let wave = Transition::new(Rgb(0, 255, 0), Spread::Everywhere);
        let mut frame = Frame::default();
        wave.render(&base, 0.0, &mut frame);
        assert_eq!((frame.get(49), frame.get(0)), (Rgb(255, 255, 255), Rgb(0, 0, 255)));
    }

    #[test]
    fn the_downward_fill_finishes_the_number_row_before_the_space_row_starts() {
        let fill = Transition { edge: 1.0, ..Transition::new(Rgb(0, 0, 255), Spread::Downward) };
        let mut frame = Frame::default();
        fill.render(&filled(Rgb(0, 0, 0)), 1.5 / fill.speed, &mut frame);
        assert_eq!(frame.get(9), Rgb(0, 0, 255));
        assert_eq!(frame.get(45), Rgb(0, 0, 0));
        let lights_outside_keys = (0..128u8).filter(|led| crate::layout::key(*led).is_none()).all(|led| frame.get(led) == Rgb(0, 0, 0));
        assert!(lights_outside_keys);
    }
}
