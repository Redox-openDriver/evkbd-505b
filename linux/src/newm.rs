use std::path::{Path, PathBuf};

use evkbd_core::light::Rgb;

pub const PALETTE: &str = "palette";
pub const COLORS: &str = "colors.json";
const FROM_WALLPAPER: &str = "caulis-palette:";

pub fn colours_folder() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME").filter(|dir| Path::new(dir).is_absolute()) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&std::env::var_os("HOME")?).join(".cache"),
    };
    Some(base.join("newm"))
}

fn value_of<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let quoted = format!("\"{key}\"");
    let after = &json[json.find(&quoted)? + quoted.len()..];
    let after = after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    Some(&after[..after.find('"')?])
}

pub fn screen_color(palette: &str, colors: &str) -> Option<Rgb> {
    let palette = palette.trim();
    if palette.is_empty() {
        return None;
    }
    let key = if palette.starts_with(FROM_WALLPAPER) { "primary" } else { "accent" };
    Rgb::parse(value_of(colors, key)?)
}

pub fn read_screen_color(folder: &Path) -> Option<Rgb> {
    let palette = std::fs::read_to_string(folder.join(PALETTE)).ok()?;
    let colors = std::fs::read_to_string(folder.join(COLORS)).ok()?;
    screen_color(&palette, &colors)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEME: &str = "{\n  \"rose\": \"#f49ac1\",\n  \"accent2\": \"#c4a5f2\",\n  \"accent\": \"#f49ac1\",\n  \"primary\": \"#000000\"\n}\n";
    const WALLPAPER: &str = "{\n  \"primary\": \"#a2c7c1\",\n  \"on_primary\": \"#152e2b\"\n}\n";

    #[test]
    fn a_theme_gives_its_accent_and_a_wallpaper_palette_its_primary() {
        assert_eq!(screen_color("rosea\n", THEME), Some(Rgb(0xf4, 0x9a, 0xc1)));
        assert_eq!(screen_color("caulis-palette:#2a6059:neutral\n", WALLPAPER), Some(Rgb(0xa2, 0xc7, 0xc1)));
    }

    #[test]
    fn nothing_usable_means_no_colour() {
        assert_eq!(screen_color("", THEME), None);
        assert_eq!(screen_color("rosea", WALLPAPER), None);
        assert_eq!(screen_color("rosea", "{\"accent\": \"pink\"}"), None);
        assert_eq!(screen_color("rosea", "{\"accent\" \"#f49ac1\"}"), None);
        assert_eq!(screen_color("rosea", "{\"accent\": \"#f49ac1"), None);
        assert_eq!(value_of("{\"accent2\": \"#c4a5f2\"}", "accent"), None);
    }
}
