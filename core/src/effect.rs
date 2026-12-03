use core::f32::consts::TAU;

use crate::layout::{KEYS, Key, ROWS, WIDTH};
use crate::light::{Frame, Linear, Rgb, smooth};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Effect {
    #[default]
    Steady,
    Breathe,
    Shimmer,
    Drift,
    Tide,
    Ripple,
    Aurora,
    Sparkle,
    Heartbeat,
}

pub const EFFECTS: [Effect; 9] =
    [Effect::Steady, Effect::Breathe, Effect::Shimmer, Effect::Drift, Effect::Tide, Effect::Ripple, Effect::Aurora, Effect::Sparkle, Effect::Heartbeat];

const MIDDLE: (f32, f32) = (WIDTH / 2.0, ROWS as f32 / 2.0);
const SPARK_SLOT_MS: u64 = 350;
const SPARK_SLOTS: u64 = 5;
const SPARK_CHANCE: f32 = 0.01;

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Effect::Steady => "steady",
            Effect::Breathe => "breathe",
            Effect::Shimmer => "shimmer",
            Effect::Drift => "drift",
            Effect::Tide => "tide",
            Effect::Ripple => "ripple",
            Effect::Aurora => "aurora",
            Effect::Sparkle => "sparkle",
            Effect::Heartbeat => "heartbeat",
        }
    }

    pub fn from_name(name: &str) -> Option<Effect> {
        EFFECTS.into_iter().find(|effect| effect.name() == name)
    }

    fn index(self) -> usize {
        EFFECTS.iter().position(|&effect| effect == self).unwrap_or(0)
    }

    pub fn next(self) -> Effect {
        EFFECTS[(self.index() + 1) % EFFECTS.len()]
    }

    pub fn previous(self) -> Effect {
        EFFECTS[(self.index() + EFFECTS.len() - 1) % EFFECTS.len()]
    }

    pub fn animated(self) -> bool {
        self != Effect::Steady
    }

    pub fn render(self, color: Rgb, millis: u64, frame: &mut Frame) {
        let base = Linear::of(color);
        for key in &KEYS {
            frame.set(key.led, self.light(base, key, millis).rgb());
        }
    }

    fn light(self, base: Linear, key: &Key, millis: u64) -> Linear {
        let (x, y) = key.center();
        let seed = u32::from(key.led);
        let from_middle = libm::hypotf(x - MIDDLE.0, y - MIDDLE.1);
        match self {
            Effect::Steady => base,
            Effect::Breathe => {
                let breath = swell(phase(millis, 7000, -0.012 * from_middle));
                base.scale(0.55 + 0.45 * breath).lift(0.05 * breath)
            }
            Effect::Shimmer => {
                let slow = wave(millis, 3800 + jitter(seed, 1, 3400), noise(seed, 2));
                let quick = wave(millis, 2300 + jitter(seed, 3, 1900), noise(seed, 4));
                let glint = 0.5 + 0.3 * slow + 0.2 * quick;
                base.turn(5.5 * slow - 2.5).scale(0.78 + 0.22 * glint).lift(0.06 * glint * glint)
            }
            Effect::Drift => {
                let flow = TAU * phase(millis, 16000, y * 0.035 - x / WIDTH * 0.8);
                base.turn(9.0 * libm::sinf(flow) - 5.0).scale(0.86 + 0.14 * libm::cosf(flow))
            }
            Effect::Tide => {
                let crest = (f32::from(ROWS) + 1.5) - phase(millis, 6500, 0.0) * (f32::from(ROWS) + 3.0);
                let wash = libm::expf(-square((y + (x - MIDDLE.0) * 0.04 - crest) / 1.1));
                base.turn(-7.0 * (1.0 - wash)).scale(0.6 + 0.4 * wash).lift(0.1 * wash)
            }
            Effect::Ripple => {
                let age = phase(millis, 5200, 0.0);
                let ring = libm::expf(-square((from_middle - (age * 15.6 - 2.5)) / 1.3)) * (1.0 - age);
                base.scale(0.6 + 0.4 * ring).lift(0.1 * ring)
            }
            Effect::Aurora => {
                let across = x / WIDTH;
                let veil = wave(millis, 23000, across * 0.9 + y * 0.13);
                let fold = wave(millis, 37000, y * 0.21 - across * 0.6 + 0.4);
                let thread = wave(millis, 17000, across * 1.7 - y * 0.1 + 0.7);
                let glow = 0.5 + 0.25 * veil + 0.15 * fold + 0.1 * thread;
                base.turn(3.0 * veil - 8.5 * (fold + 1.0)).scale(0.68 + 0.32 * glow).lift(0.07 * glow * glow)
            }
            Effect::Sparkle => {
                let glint = spark(seed, millis);
                base.scale(0.72 + 0.28 * glint).lift(0.3 * glint)
            }
            Effect::Heartbeat => {
                let beat = phase(millis, 2000, -0.012 * from_middle) * 2.0;
                let pulse = (libm::expf(-square((beat - 0.42) / 0.17)) + 0.55 * libm::expf(-square((beat - 0.86) / 0.2))).min(1.0);
                base.scale(0.62 + 0.38 * pulse).lift(0.06 * pulse)
            }
        }
    }
}

fn phase(millis: u64, period: u64, offset: f32) -> f32 {
    let turn = (millis % period) as f32 / period as f32 + offset;
    turn - libm::floorf(turn)
}

fn wave(millis: u64, period: u64, offset: f32) -> f32 {
    libm::sinf(TAU * phase(millis, period, offset))
}

fn swell(phase: f32) -> f32 {
    0.5 - 0.5 * libm::cosf(TAU * phase)
}

fn square(value: f32) -> f32 {
    value * value
}

fn noise(seed: u32, salt: u32) -> f32 {
    let mut mixed = seed.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    mixed ^= mixed >> 16;
    mixed = mixed.wrapping_mul(0x7feb_352d);
    mixed ^= mixed >> 15;
    mixed = mixed.wrapping_mul(0x846c_a68b);
    mixed ^= mixed >> 16;
    (mixed >> 8) as f32 / (1u32 << 24) as f32
}

fn jitter(seed: u32, salt: u32, spread: u64) -> u64 {
    (noise(seed, salt) * spread as f32) as u64
}

fn spark(seed: u32, millis: u64) -> f32 {
    let slot = millis / SPARK_SLOT_MS;
    (0..SPARK_SLOTS)
        .filter_map(|back| slot.checked_sub(back))
        .filter(|&start| noise(seed, (start as u32) ^ 0x5bd1_e995) < SPARK_CHANCE)
        .map(|start| {
            let age = (millis - start * SPARK_SLOT_MS) as f32 / (SPARK_SLOT_MS * SPARK_SLOTS) as f32;
            if age < 0.35 { smooth(age / 0.35) } else { 1.0 - smooth((age - 0.35) / 0.65) }
        })
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::key;

    const PINK: Rgb = Rgb(0xff, 0x6f, 0xae);
    const TICK_MS: u64 = 40;

    fn frame(effect: Effect, millis: u64) -> Frame {
        let mut frame = Frame::default();
        effect.render(PINK, millis, &mut frame);
        frame
    }

    #[test]
    fn names_are_unique_and_next_and_previous_walk_the_whole_ring() {
        for effect in EFFECTS {
            assert_eq!(Effect::from_name(effect.name()), Some(effect));
            assert_eq!(effect.next().previous(), effect);
        }
        let mut seen = alloc::vec![Effect::Steady];
        while let Some(next) = seen.last().map(|effect| effect.next()).filter(|next| *next != Effect::Steady) {
            seen.push(next);
        }
        assert_eq!(seen.len(), EFFECTS.len());
        assert_eq!(Effect::Steady.previous(), Effect::Heartbeat);
        assert_eq!(Effect::from_name("disco"), None);
    }

    #[test]
    fn steady_holds_the_colour_and_no_effect_lights_anything_but_keys() {
        assert_eq!(frame(Effect::Steady, 0), frame(Effect::Steady, 123_456));
        assert!(KEYS.iter().all(|key| frame(Effect::Steady, 0).get(key.led) == PINK));
        for effect in EFFECTS {
            let lit = frame(effect, 5000);
            assert!((0..128u8).filter(|led| key(*led).is_none()).all(|led| lit.get(led) == Rgb(0, 0, 0)));
        }
    }

    #[test]
    fn every_effect_keeps_to_shades_of_its_one_colour() {
        let base = Linear::of(PINK);
        let pale = base.lift(0.35);
        for effect in EFFECTS {
            for millis in (0..60_000).step_by(97) {
                let lit = frame(effect, millis);
                for key in &KEYS {
                    let shade = Linear::of(lit.get(key.led));
                    assert!(shade.0 >= base.0 * 0.5 && shade.0 <= pale.0 + 0.01, "{effect:?} {millis} {shade:?}");
                    assert!(shade.1 <= pale.1 + 0.02 && shade.2 <= pale.2 + 0.08, "{effect:?} {millis} {shade:?}");
                }
            }
        }
    }

    #[test]
    fn every_effect_flows_without_jumps_between_frames() {
        for effect in EFFECTS {
            let mut before = frame(effect, 0);
            for millis in (TICK_MS..90_000).step_by(TICK_MS as usize) {
                let now = frame(effect, millis);
                let jump = before.0.iter().zip(now.0.iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                assert!(jump <= 12, "{effect:?} jumps by {jump} at {millis} ms");
                before = now;
            }
        }
    }

    #[test]
    fn animated_effects_move_and_shimmer_moves_each_key_on_its_own() {
        for effect in EFFECTS.into_iter().filter(|effect| effect.animated()) {
            assert!((0..20).any(|step| frame(effect, step * 500) != frame(effect, 0)), "{effect:?} stands still");
        }
        let lit = frame(Effect::Shimmer, 10_000);
        let distinct = KEYS.iter().map(|key| lit.get(key.led)).filter(|shade| *shade != lit.get(KEYS[0].led)).count();
        assert!(distinct > KEYS.len() / 2);
    }

    #[test]
    fn sparkles_are_rare_and_fade_back_to_the_colour() {
        let lit: alloc::vec::Vec<usize> = (0..400u64).map(|step| KEYS.iter().filter(|key| spark(u32::from(key.led), step * 250) > 0.05).count()).collect();
        let average = lit.iter().sum::<usize>() as f32 / lit.len() as f32;
        assert!((0.5..6.0).contains(&average), "{average}");
        assert!(lit.iter().all(|&count| count < 15));
    }
}
