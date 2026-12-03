use core::str::SplitAsciiWhitespace;

use crate::effect::Effect;
use crate::light::{FROM_SIX_AND_SEVEN, Rgb, Spread, Sweep, Transition};

pub const MAX_LINE: usize = 256;
const SLOWEST: f32 = 0.5;
const FASTEST: f32 = 100.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Named(Effect),
    Next,
    Previous,
}

impl Choice {
    pub fn resolve(self, current: Effect) -> Effect {
        match self {
            Choice::Named(effect) => effect,
            Choice::Next => current.next(),
            Choice::Previous => current.previous(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Request {
    Paint(Transition),
    Play(Choice, Sweep),
    Status,
    Release,
    Learn,
    Apply,
    Restore,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    Empty,
    UnknownCommand,
    BadColour,
    BadSpread,
    BadSpeed,
    UnknownEffect,
    TooLong,
    NoKeyboard,
    Timeout,
    Busy,
    KeysUnsafe,
    KeysBroken,
    WriteFailed,
    VerifyFailed,
}

impl Problem {
    pub fn code(self) -> &'static str {
        match self {
            Problem::Empty => "empty",
            Problem::UnknownCommand => "unknown-command",
            Problem::BadColour => "bad-colour",
            Problem::BadSpread => "bad-spread",
            Problem::BadSpeed => "bad-speed",
            Problem::UnknownEffect => "unknown-effect",
            Problem::TooLong => "too-long",
            Problem::NoKeyboard => "no-keyboard",
            Problem::Timeout => "timeout",
            Problem::Busy => "busy",
            Problem::KeysUnsafe => "keys-unsafe",
            Problem::KeysBroken => "keys-broken",
            Problem::WriteFailed => "write-failed",
            Problem::VerifyFailed => "verify-failed",
        }
    }

    pub fn from_code(code: &str) -> Option<Problem> {
        [
            Problem::Empty,
            Problem::UnknownCommand,
            Problem::BadColour,
            Problem::BadSpread,
            Problem::BadSpeed,
            Problem::UnknownEffect,
            Problem::TooLong,
            Problem::NoKeyboard,
            Problem::Timeout,
            Problem::Busy,
            Problem::KeysUnsafe,
            Problem::KeysBroken,
            Problem::WriteFailed,
            Problem::VerifyFailed,
        ]
        .into_iter()
        .find(|problem| problem.code() == code)
    }
}

fn spread(word: &str) -> Option<Spread> {
    match word {
        "wave" => Some(FROM_SIX_AND_SEVEN),
        "down" => Some(Spread::Downward),
        "all" => Some(Spread::Everywhere),
        _ => None,
    }
}

fn sweep(mut words: SplitAsciiWhitespace) -> Result<Sweep, Problem> {
    let mut sweep = Sweep::default();
    if let Some(word) = words.next() {
        sweep.spread = spread(word).ok_or(Problem::BadSpread)?;
    }
    if let Some(word) = words.next() {
        sweep.speed = word.parse::<f32>().ok().filter(|speed| (SLOWEST..=FASTEST).contains(speed)).ok_or(Problem::BadSpeed)?;
    }
    match words.next() {
        Some(_) => Err(Problem::UnknownCommand),
        None => Ok(sweep),
    }
}

pub fn parse(line: &str) -> Result<Request, Problem> {
    if line.len() > MAX_LINE {
        return Err(Problem::TooLong);
    }
    let mut words = line.split_ascii_whitespace();
    match words.next() {
        None => Err(Problem::Empty),
        Some("status") => Ok(Request::Status),
        Some("release") => Ok(Request::Release),
        Some("learn") => Ok(Request::Learn),
        Some("apply") => Ok(Request::Apply),
        Some("restore") => Ok(Request::Restore),
        Some("paint") => {
            let color = words.next().and_then(Rgb::parse).ok_or(Problem::BadColour)?;
            Ok(Request::Paint(sweep(words)?.onto(color)))
        }
        Some("effect") => {
            let choice = match words.next() {
                Some("next") => Choice::Next,
                Some("previous") => Choice::Previous,
                word => Choice::Named(word.and_then(Effect::from_name).ok_or(Problem::UnknownEffect)?),
            };
            Ok(Request::Play(choice, sweep(words)?))
        }
        Some(_) => Err(Problem::UnknownCommand),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_takes_a_colour_then_an_optional_spread_and_speed() {
        let Ok(Request::Paint(wave)) = parse("paint 8a2be2") else { panic!() };
        assert_eq!((wave.to, wave.spread, wave.speed), (Rgb(0x8a, 0x2b, 0xe2), FROM_SIX_AND_SEVEN, 8.0));
        let Ok(Request::Paint(fill)) = parse("paint #00ffff down 4") else { panic!() };
        assert_eq!((fill.spread, fill.speed), (Spread::Downward, 4.0));
        assert_eq!(parse("  status \n"), Ok(Request::Status));
        assert_eq!(parse("release"), Ok(Request::Release));
    }

    #[test]
    fn effect_takes_a_name_or_a_step_then_the_same_optional_spread_and_speed() {
        assert_eq!(parse("effect shimmer"), Ok(Request::Play(Choice::Named(Effect::Shimmer), Sweep::default())));
        assert_eq!(parse("effect next all 3"), Ok(Request::Play(Choice::Next, Sweep { spread: Spread::Everywhere, speed: 3.0 })));
        assert_eq!(parse("effect previous"), Ok(Request::Play(Choice::Previous, Sweep::default())));
        assert_eq!(parse("effect"), Err(Problem::UnknownEffect));
        assert_eq!(parse("effect disco"), Err(Problem::UnknownEffect));
        assert_eq!(parse("effect tide sideways"), Err(Problem::BadSpread));
        assert_eq!(parse("effect tide all 3 more"), Err(Problem::UnknownCommand));
        assert_eq!(Choice::Next.resolve(Effect::Heartbeat), Effect::Steady);
        assert_eq!(Choice::Previous.resolve(Effect::Steady), Effect::Heartbeat);
        assert_eq!(Choice::Named(Effect::Tide).resolve(Effect::Aurora), Effect::Tide);
        assert_eq!(Problem::from_code("unknown-effect"), Some(Problem::UnknownEffect));
    }

    #[test]
    fn anything_else_is_refused_with_a_code_the_client_can_translate() {
        assert_eq!(parse(""), Err(Problem::Empty));
        assert_eq!(parse("paint"), Err(Problem::BadColour));
        assert_eq!(parse("paint zzzzzz"), Err(Problem::BadColour));
        assert_eq!(parse("paint ffffff sideways"), Err(Problem::BadSpread));
        assert_eq!(parse("paint ffffff all 0"), Err(Problem::BadSpeed));
        assert_eq!(parse("paint ffffff all 4 extra"), Err(Problem::UnknownCommand));
        assert_eq!(parse("rm -rf /"), Err(Problem::UnknownCommand));
        assert_eq!(parse(&"x".repeat(MAX_LINE + 1)), Err(Problem::TooLong));
        assert_eq!(Problem::from_code("bad-speed"), Some(Problem::BadSpeed));
    }
}
