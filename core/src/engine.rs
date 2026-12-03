use crate::effect::Effect;
use crate::light::{Frame, Rgb, Transition, filled};

pub const FRAME_MS: u64 = 40;
pub const KEEP_ALIVE_MS: u64 = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Output {
    Frame,
    KeepAlive,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scene {
    pub color: Rgb,
    pub effect: Effect,
}

pub struct Engine {
    shown: Frame,
    base: Frame,
    moving: Option<(Transition, u64)>,
    scene: Scene,
    last_sent: Option<u64>,
    fresh: bool,
}

impl Engine {
    pub fn take_over(visible: Rgb) -> Engine {
        Engine {
            shown: filled(visible),
            base: filled(visible),
            moving: None,
            scene: Scene { color: visible, effect: Effect::Steady },
            last_sent: None,
            fresh: true,
        }
    }

    pub fn scene(&self) -> Scene {
        self.scene
    }

    pub fn shown(&self) -> &Frame {
        &self.shown
    }

    pub fn resend(&mut self) {
        self.fresh = true;
    }

    pub fn moving(&self) -> bool {
        self.moving.is_some()
    }

    pub fn show(&mut self, now: u64, scene: Scene, transition: Transition) {
        self.base = self.shown.clone();
        self.scene = scene;
        self.moving = Some((transition, now));
    }

    pub fn paint(&mut self, now: u64, transition: Transition) {
        self.show(now, Scene { color: transition.to, ..self.scene }, transition);
    }

    pub fn tick(&mut self, now: u64) -> (Output, u64) {
        let mut frame = Frame::default();
        self.scene.effect.render(self.scene.color, now, &mut frame);
        if let Some((transition, started)) = self.moving {
            let elapsed = now.saturating_sub(started) as f32 / 1000.0;
            transition.blend(&self.base, elapsed, &mut frame);
            if elapsed >= transition.seconds() {
                self.moving = None;
            }
        }
        let busy = self.moving.is_some() || self.scene.effect.animated();
        let since = self.last_sent.map_or(KEEP_ALIVE_MS, |sent| now.saturating_sub(sent));
        let output = if self.fresh || frame != self.shown {
            Output::Frame
        } else if since >= KEEP_ALIVE_MS {
            Output::KeepAlive
        } else {
            let left = KEEP_ALIVE_MS - since;
            return (Output::Nothing, if busy { FRAME_MS.min(left) } else { left });
        };
        self.shown = frame;
        self.fresh = false;
        self.last_sent = Some(now);
        (output, if busy { FRAME_MS } else { KEEP_ALIVE_MS })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::KEYS;
    use crate::light::{FROM_SIX_AND_SEVEN, Spread};

    #[test]
    fn taking_over_shows_the_keyboards_own_colour_once_then_only_keeps_alive() {
        let mut engine = Engine::take_over(Rgb(0, 255, 255));
        let (first, wait) = engine.tick(0);
        assert_eq!((first, wait), (Output::Frame, KEEP_ALIVE_MS));
        assert_eq!(engine.shown(), &filled(Rgb(0, 255, 255)));
        assert_eq!(engine.tick(100), (Output::Nothing, 100));
        assert_eq!(engine.tick(200).0, Output::KeepAlive);
        assert_eq!(engine.tick(399).0, Output::Nothing);
        assert_eq!(engine.tick(400).0, Output::KeepAlive);
    }

    #[test]
    fn a_paint_streams_every_changed_frame_until_the_wave_has_crossed_the_keyboard_then_rests() {
        let mut engine = Engine::take_over(Rgb(0, 255, 255));
        engine.tick(0);
        let wave = Transition::new(Rgb(138, 43, 226), FROM_SIX_AND_SEVEN);
        let length = (wave.seconds() * 1000.0) as u64;
        engine.paint(1000, wave);
        let (mut now, mut last, mut frames) = (1000, 1000, 0);
        while engine.moving() {
            let (output, wait) = engine.tick(now);
            assert_eq!(wait, if engine.moving() { FRAME_MS } else { KEEP_ALIVE_MS });
            frames += u64::from(output == Output::Frame);
            last = now;
            now += wait;
        }
        assert!(frames + 2 >= length / FRAME_MS);
        assert_eq!(engine.scene().color, Rgb(138, 43, 226));
        assert_eq!(engine.shown(), &filled(Rgb(138, 43, 226)));
        assert_eq!(engine.tick(last + FRAME_MS).0, Output::Nothing);
        assert_eq!(engine.tick(last + KEEP_ALIVE_MS).0, Output::KeepAlive);
    }

    #[test]
    fn a_paint_in_the_middle_of_another_starts_from_the_colours_on_the_keys() {
        let mut engine = Engine::take_over(Rgb(0, 0, 0));
        engine.paint(0, Transition::new(Rgb(255, 0, 0), Spread::Downward));
        assert_eq!(engine.tick(300).0, Output::Frame);
        let halfway = engine.shown().clone();
        engine.paint(300, Transition::new(Rgb(0, 0, 255), Spread::Everywhere));
        assert_eq!(engine.tick(300), (Output::Nothing, FRAME_MS));
        assert_eq!(engine.shown(), &halfway);
    }

    #[test]
    fn an_effect_keeps_streaming_only_the_frames_that_change_and_never_goes_quiet() {
        let mut engine = Engine::take_over(Rgb(0xff, 0x6f, 0xae));
        engine.tick(0);
        let scene = Scene { effect: Effect::Breathe, ..engine.scene() };
        engine.show(0, scene, Transition::new(scene.color, Spread::Everywhere));
        let (mut now, mut quiet, mut frames, mut ticks) = (0, 0, 0, 0);
        while now < 20_000 {
            let (output, wait) = engine.tick(now);
            assert_eq!(wait, FRAME_MS);
            quiet = if output == Output::Nothing { quiet + wait } else { 0 };
            assert!(quiet < KEEP_ALIVE_MS);
            frames += usize::from(output == Output::Frame);
            ticks += 1;
            now += wait;
        }
        assert!(frames > ticks / 4 && frames < ticks);
    }

    #[test]
    fn switching_effects_fades_from_what_the_keys_show_and_settles_on_the_new_effect() {
        let mut engine = Engine::take_over(Rgb(0xff, 0x6f, 0xae));
        let shimmer = Scene { effect: Effect::Shimmer, ..engine.scene() };
        engine.show(0, shimmer, Transition::new(shimmer.color, FROM_SIX_AND_SEVEN));
        let mut now = 0;
        while engine.moving() {
            engine.tick(now);
            now += FRAME_MS;
        }
        engine.tick(now);
        let before = engine.shown().clone();
        let steady = Scene { effect: Effect::Steady, ..shimmer };
        engine.show(now, steady, Transition::new(steady.color, Spread::Everywhere));
        engine.tick(now);
        assert_eq!(engine.shown(), &before);
        while engine.moving() {
            now += FRAME_MS;
            engine.tick(now);
        }
        assert!(KEYS.iter().all(|key| engine.shown().get(key.led) == Rgb(0xff, 0x6f, 0xae)));
        assert_eq!(engine.tick(now + FRAME_MS).1, KEEP_ALIVE_MS - FRAME_MS);
    }
}
