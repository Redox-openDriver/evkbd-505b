use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use drv_i18n::{Catalog, Fail, Msg, as_msg};
use evkbd_core::api::Problem;
use evkbd_core::effect::{EFFECTS, Effect};
use evkbd_core::keys::{self, Action, Broken, Layout, Playback};
use evkbd_core::launch::{self, Launchers, Program};
use evkbd_linux::launcher::{self, Refusal};

type BoxError = Box<dyn std::error::Error>;

const LEARN_WAIT: Duration = Duration::from_secs(20);
const KNOWN_KEYS: [(u16, &str); 8] = [
    (0x018a, "ctl-key-mail"),
    (0x0192, "ctl-key-calculator"),
    (0x0194, "ctl-key-computer"),
    (0x0196, "ctl-key-browser"),
    (0x0183, "ctl-key-player"),
    (0x0223, "ctl-key-home"),
    (0x0221, "ctl-key-search"),
    (0x018e, "ctl-key-calendar"),
];

const EFFECT_TITLES: [(Effect, &str); 9] = [
    (Effect::Steady, "ctl-effect-steady"),
    (Effect::Breathe, "ctl-effect-breathe"),
    (Effect::Shimmer, "ctl-effect-shimmer"),
    (Effect::Drift, "ctl-effect-drift"),
    (Effect::Tide, "ctl-effect-tide"),
    (Effect::Ripple, "ctl-effect-ripple"),
    (Effect::Aurora, "ctl-effect-aurora"),
    (Effect::Sparkle, "ctl-effect-sparkle"),
    (Effect::Heartbeat, "ctl-effect-heartbeat"),
];

const PROBLEMS: [(Problem, &str); 14] = [
    (Problem::Empty, "ctl-problem-empty"),
    (Problem::UnknownCommand, "ctl-problem-unknown-command"),
    (Problem::BadColour, "ctl-problem-bad-colour"),
    (Problem::BadSpread, "ctl-problem-bad-spread"),
    (Problem::BadSpeed, "ctl-problem-bad-speed"),
    (Problem::UnknownEffect, "ctl-problem-unknown-effect"),
    (Problem::TooLong, "ctl-problem-too-long"),
    (Problem::NoKeyboard, "ctl-problem-no-keyboard"),
    (Problem::Timeout, "ctl-problem-timeout"),
    (Problem::Busy, "ctl-problem-busy"),
    (Problem::KeysUnsafe, "ctl-problem-keys-unsafe"),
    (Problem::KeysBroken, "ctl-problem-keys-broken"),
    (Problem::WriteFailed, "ctl-problem-write-failed"),
    (Problem::VerifyFailed, "ctl-problem-verify-failed"),
];

fn broken(problem: &Broken) -> Fail {
    let key = match problem {
        Broken::Line(_) => "ctl-keys-line",
        Broken::Key(_) => "ctl-keys-key",
        Broken::Action(_) => "ctl-keys-action",
        Broken::Fn(_) => "ctl-keys-fn",
        Broken::Macro(_) => "ctl-keys-macro",
        Broken::Step(_) => "ctl-keys-step",
        Broken::Twice(_) => "ctl-keys-twice",
        Broken::Text(_) => "ctl-keys-text",
        Broken::Full => "ctl-keys-full",
    };
    Fail::new(key).num("line", problem.line().unwrap_or(0))
}

fn describe(catalog: &Catalog, layout: &Layout, action: Action) -> String {
    match action {
        Action::Macro { index, mode } => {
            let name = layout.macros.get(usize::from(index)).map_or("?", |known| known.name.as_str());
            let message = match mode {
                Playback::Once => Msg::new("ctl-keys-plays-once").arg("name", name),
                Playback::WhileHeld => Msg::new("ctl-keys-plays-held").arg("name", name),
                Playback::Times(count) => Msg::new("ctl-keys-plays-times").arg("name", name).num("count", count),
            };
            catalog.render(&message)
        }
        Action::Consumer(usage) if layout.text_for(usage).is_some() => {
            let index = usize::from(usage - keys::TEXT_BASE);
            catalog.render(&Msg::new("ctl-keys-types").arg("name", &layout.texts[index].0))
        }
        other => keys::name_of(other).unwrap_or_else(|| catalog.text("ctl-keys-unnamed")),
    }
}

fn keys_command(catalog: &Catalog, args: &[String]) -> Result<(), BoxError> {
    let say = |message: Msg| println!("{}", catalog.render(&message));
    let check = |catalog: &Catalog| -> Result<Layout, BoxError> {
        let path = evkbd_linux::keys_path().ok_or_else(|| Fail::new("dev-no-home"))?;
        if !path.exists() {
            return Err(Fail::new("ctl-keys-no-file").arg("file", path.display()).into());
        }
        if !launcher::private(&path) {
            return Err(Fail::new("svc-launch-unsafe").arg("file", path.display()).into());
        }
        let text = std::fs::read_to_string(&path)?;
        let layout = Layout::parse(&text).map_err(|problem| broken(&problem))?;
        for (slot, action) in &layout.remaps {
            let key = evkbd_core::layout::KEYS.iter().find(|key| key.led == *slot).map(|_| {
                let at = usize::from(*slot) * 3;
                keys::FACTORY[at..at + 3].to_vec()
            });
            let physical = key
                .and_then(|bytes| match bytes.as_slice() {
                    [0x20, 0x00, usage] => keys::name_of(Action::Key(*usage)),
                    [0x20, mask, 0x00] => keys::name_of(Action::Modifier(*mask)),
                    _ => None,
                })
                .unwrap_or_else(|| catalog.text("ctl-keys-unnamed"));
            println!("{}", catalog.render(&Msg::new("ctl-keys-remap").arg("key", physical).arg("action", describe(catalog, &layout, *action))));
        }
        for known in &layout.macros {
            println!("{}", catalog.render(&Msg::new("ctl-keys-macro-line").arg("name", &known.name).num("events", known.events.len())));
        }
        for (name, text) in &layout.texts {
            println!("{}", catalog.render(&Msg::new("ctl-keys-text-line").arg("name", name).num("length", text.chars().count())));
        }
        Ok(layout)
    };
    match args.first().map(String::as_str) {
        Some("check") => {
            check(catalog)?;
            say(Msg::new("ctl-keys-fine"));
        }
        Some("apply") => {
            check(catalog)?;
            let answer = ask("apply", Duration::from_secs(10))?;
            report(catalog, &answer)?;
        }
        Some("restore") => {
            let answer = ask("restore", Duration::from_secs(10))?;
            report(catalog, &answer)?;
        }
        _ => return Err(Fail::new("ctl-usage").into()),
    }
    Ok(())
}

fn report(catalog: &Catalog, answer: &str) -> Result<(), BoxError> {
    match answer.split_ascii_whitespace().collect::<Vec<_>>().as_slice() {
        ["ok", changed] => {
            println!("{}", catalog.render(&Msg::new("ctl-keys-written").arg("changed", changed)));
            Ok(())
        }
        ["error", code] => Err(problem(code).into()),
        _ => Err(Fail::new("ctl-problem-unknown").into()),
    }
}

fn key_name(catalog: &Catalog, usage: u16) -> String {
    match KNOWN_KEYS.iter().find(|(known, _)| *known == usage) {
        Some((_, key)) => catalog.text(key),
        None => catalog.render(&Msg::new("ctl-key-other").arg("usage", format!("{usage:04x}"))),
    }
}

fn refusal(refusal: Refusal) -> Fail {
    match refusal {
        Refusal::Unsafe(path) => Fail::new("svc-launch-unsafe").arg("file", path),
        Refusal::Broken(detail) => Fail::new("svc-launch-broken").arg("detail", detail),
        Refusal::Missing(path) => Fail::new("svc-launch-missing").arg("path", path),
        Refusal::Changed(path) => Fail::new("svc-launch-changed").arg("path", path),
        Refusal::Failed(path, error) => Fail::new("svc-launch-failed").arg("path", path).arg("detail", error),
    }
}

fn config() -> Result<(PathBuf, Launchers), BoxError> {
    let path = evkbd_linux::launch_path().ok_or_else(|| Fail::new("dev-no-home"))?;
    let launchers = launcher::load(&path).map_err(refusal)?;
    Ok((path, launchers))
}

fn resolve(program: &str) -> Option<PathBuf> {
    let candidate = Path::new(program);
    if candidate.is_absolute() {
        return candidate.canonicalize().ok();
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(program)).find(|path| path.is_file()).and_then(|path| path.canonicalize().ok())
}

fn confirmed() -> bool {
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "д" | "да")
}

fn trust(catalog: &Catalog, args: &[String]) -> Result<(), BoxError> {
    let [name, program, rest @ ..] = args else { return Err(Fail::new("ctl-usage").into()) };
    if !launch::name_ok(name) {
        return Err(Fail::new("ctl-bad-name").arg("name", name).into());
    }
    let path = resolve(program).ok_or_else(|| Fail::new("svc-launch-missing").arg("path", program))?;
    let text = path.to_str().filter(|text| launch::path_ok(text)).ok_or_else(|| Fail::new("ctl-bad-path").arg("path", path.display()))?.to_string();
    if rest.iter().any(|arg| arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c.is_control())) {
        return Err(Fail::new("ctl-bad-argument").into());
    }
    let mut file = launcher::executable(&path).map_err(|_| Fail::new("svc-launch-missing").arg("path", path.display()))?;
    let sha256 = launcher::digest(&mut file)?;
    println!("{}", catalog.render(&Msg::new("ctl-trust-show").arg("name", name).arg("path", &text).arg("args", rest.join(" ")).arg("hash", &sha256)));
    print!("{} ", catalog.text("ctl-trust-confirm"));
    std::io::stdout().flush()?;
    if !confirmed() {
        println!("{}", catalog.text("ctl-trust-declined"));
        return Ok(());
    }
    let (config_path, mut launchers) = config()?;
    launchers.trust(Program { name: name.clone(), sha256, path: text, args: rest.to_vec() });
    launcher::save(&config_path, &launchers)?;
    println!("{}", catalog.render(&Msg::new("ctl-trusted").arg("name", name)));
    Ok(())
}

fn ask(line: &str, wait: Duration) -> Result<String, BoxError> {
    let path = evkbd_linux::socket_path().ok_or_else(|| Fail::new("svc-no-runtime-dir"))?;
    let mut stream = UnixStream::connect(&path).map_err(|_| Fail::new("ctl-no-service").arg("socket", path.display()))?;
    stream.set_read_timeout(Some(wait))?;
    stream.write_all((line.to_string() + "\n").as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    Ok(answer)
}

fn problem(code: &str) -> Fail {
    let key = Problem::from_code(code).and_then(|problem| PROBLEMS.iter().find(|(known, _)| *known == problem)).map_or("ctl-problem-unknown", |(_, key)| key);
    Fail::new(key)
}

fn bind(catalog: &Catalog, args: &[String]) -> Result<(), BoxError> {
    let [name, rest @ ..] = args else { return Err(Fail::new("ctl-usage").into()) };
    let (config_path, mut launchers) = config()?;
    if !launchers.programs.iter().any(|program| &program.name == name) {
        return Err(Fail::new("ctl-not-trusted").arg("name", name).into());
    }
    let usage = match rest {
        [usage] => u16::from_str_radix(usage, 16).map_err(|_| Fail::new("ctl-bad-usage").arg("usage", usage))?,
        [] => {
            println!("{}", catalog.text("ctl-press-now"));
            let answer = ask("learn", LEARN_WAIT)?;
            match answer.split_ascii_whitespace().collect::<Vec<_>>().as_slice() {
                ["ok", usage] => u16::from_str_radix(usage, 16).map_err(|_| Fail::new("ctl-problem-unknown"))?,
                ["error", code] => return Err(problem(code).into()),
                _ => return Err(Fail::new("ctl-problem-unknown").into()),
            }
        }
        _ => return Err(Fail::new("ctl-usage").into()),
    };
    launchers.bind(usage, name);
    launcher::save(&config_path, &launchers)?;
    println!("{}", catalog.render(&Msg::new("ctl-bound").arg("key", key_name(catalog, usage)).arg("name", name)));
    Ok(())
}

fn forget(catalog: &Catalog, args: &[String]) -> Result<(), BoxError> {
    let [name] = args else { return Err(Fail::new("ctl-usage").into()) };
    let (config_path, mut launchers) = config()?;
    if !launchers.forget(name) {
        return Err(Fail::new("ctl-not-trusted").arg("name", name).into());
    }
    launcher::save(&config_path, &launchers)?;
    println!("{}", catalog.render(&Msg::new("ctl-forgotten").arg("name", name)));
    Ok(())
}

fn list(catalog: &Catalog) -> Result<(), BoxError> {
    let (_, launchers) = config()?;
    if launchers.programs.is_empty() {
        println!("{}", catalog.text("ctl-list-empty"));
    }
    for program in &launchers.programs {
        let state = match launcher::executable(Path::new(&program.path)).and_then(|mut file| launcher::digest(&mut file)) {
            Ok(hash) if hash == program.sha256 => "ctl-list-intact",
            Ok(_) => "ctl-list-changed",
            Err(_) => "ctl-list-missing",
        };
        println!(
            "{}",
            catalog.render(
                &Msg::new("ctl-list-program")
                    .arg("name", &program.name)
                    .arg("path", &program.path)
                    .arg("args", program.args.join(" "))
                    .arg("state", catalog.text(state))
            )
        );
    }
    for (usage, name) in launchers.bindings() {
        println!("{}", catalog.render(&Msg::new("ctl-list-binding").arg("key", key_name(catalog, usage)).arg("name", name)));
    }
    Ok(())
}

fn sweep(words: &[String]) -> Result<String, BoxError> {
    let mut spread = "wave";
    let mut speed = None;
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--down" => spread = "down",
            "--all" => spread = "all",
            "--speed" => speed = Some(rest.next().ok_or_else(|| Fail::new("ctl-usage"))?.clone()),
            other => return Err(Fail::new("dev-bad-option").arg("value", other).into()),
        }
    }
    Ok(match speed {
        Some(speed) => format!("{spread} {speed}"),
        None => spread.to_string(),
    })
}

fn request(args: &[String]) -> Result<String, BoxError> {
    match args.first().map(String::as_str) {
        Some("status") => Ok(String::from("status")),
        Some("release") => Ok(String::from("release")),
        Some(command @ ("paint" | "effect")) => {
            let target = args.get(1).ok_or_else(|| Fail::new("ctl-usage"))?;
            Ok(format!("{command} {target} {}", sweep(&args[2..])?))
        }
        _ => Err(Fail::new("ctl-usage").into()),
    }
}

fn effect_title(catalog: &Catalog, name: &str) -> String {
    EFFECT_TITLES.iter().find(|(effect, _)| effect.name() == name).map_or_else(|| name.to_string(), |(_, key)| catalog.text(key))
}

fn effects(catalog: &Catalog) -> Result<(), BoxError> {
    let current = ask("status", Duration::from_secs(2)).ok().and_then(|answer| answer.split_ascii_whitespace().nth(4).map(str::to_string));
    println!("{}", catalog.text("ctl-effects-title"));
    for effect in EFFECTS {
        let key = if current.as_deref() == Some(effect.name()) { "ctl-effects-current" } else { "ctl-effects-line" };
        println!("{}", catalog.render(&Msg::new(key).arg("name", effect.name()).arg("title", effect_title(catalog, effect.name()))));
    }
    Ok(())
}

fn run(catalog: &Catalog) -> Result<(), BoxError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), None | Some("help" | "--help" | "-h")) {
        println!("{}", catalog.text("ctl-usage"));
        return Ok(());
    }
    match args.first().map(String::as_str) {
        Some("trust") => return trust(catalog, &args[1..]),
        Some("bind") => return bind(catalog, &args[1..]),
        Some("forget") => return forget(catalog, &args[1..]),
        Some("list") => return list(catalog),
        Some("keys") => return keys_command(catalog, &args[1..]),
        Some("effect") if args.len() == 1 => return effects(catalog),
        _ => {}
    }
    let line = request(&args)?;
    let path = evkbd_linux::socket_path().ok_or_else(|| Fail::new("svc-no-runtime-dir"))?;
    let mut stream = UnixStream::connect(&path).map_err(|_| Fail::new("ctl-no-service").arg("socket", path.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all((line.clone() + "\n").as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    let words: Vec<&str> = answer.split_ascii_whitespace().collect();
    match words.as_slice() {
        ["ok", color, presence, motion, effect] => {
            let presence = match *presence {
                "keyboard" => catalog.text("ctl-presence-keyboard"),
                "released" => catalog.text("ctl-presence-released"),
                _ => catalog.text("ctl-presence-absent"),
            };
            let motion = catalog.text(if *motion == "moving" { "ctl-motion-moving" } else { "ctl-motion-resting" });
            let effect = effect_title(catalog, effect);
            println!("{}", catalog.render(&Msg::new("ctl-status").arg("color", color).arg("effect", effect).arg("presence", presence).arg("motion", motion)));
        }
        ["ok", name] if line.starts_with("effect") => println!("{}", catalog.render(&Msg::new("ctl-effect-now").arg("effect", effect_title(catalog, name)))),
        ["ok"] if line.starts_with("paint") => println!("{}", catalog.text("ctl-painted")),
        ["ok"] => println!("{}", catalog.text("ctl-released")),
        ["error", code] => {
            let key =
                Problem::from_code(code).and_then(|problem| PROBLEMS.iter().find(|(known, _)| *known == problem)).map_or("ctl-problem-unknown", |(_, key)| key);
            return Err(Fail::new(key).into());
        }
        _ => return Err(Fail::new("ctl-problem-unknown").into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let catalog = evkbd_linux::catalog();
    match run(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", catalog.render(&as_msg(e.as_ref(), "dev-error")));
            ExitCode::FAILURE
        }
    }
}
