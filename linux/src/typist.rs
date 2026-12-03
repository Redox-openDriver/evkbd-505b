use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, FromRawFd, OwnedFd};

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

const XKB_V1: u32 = 1;
const KEYS_PER_MAP: usize = 200;

#[derive(Debug)]
pub enum Trouble {
    NoDisplay,
    Unsupported,
    Lost(String),
    Memory(io::Error),
}

struct Quiet;

impl Dispatch<WlRegistry, GlobalListContents> for Quiet {
    fn event(_: &mut Self, _: &WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(Quiet: ignore WlSeat);
delegate_noop!(Quiet: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Quiet: ZwpVirtualKeyboardV1);

fn keysym(c: char) -> String {
    match c {
        '\n' => String::from("Return"),
        '\t' => String::from("Tab"),
        c => format!("U{:04X}", u32::from(c)),
    }
}

pub fn keymap(symbols: &[char]) -> String {
    let mut out = String::from("xkb_keymap {\nxkb_keycodes \"evkbd\" {\nminimum = 8;\nmaximum = 255;\n");
    for index in 0..symbols.len() {
        out.push_str(&format!("<K{index}> = {};\n", index + 9));
    }
    out.push_str("};\nxkb_types \"evkbd\" { include \"complete\" };\nxkb_compatibility \"evkbd\" { include \"complete\" };\nxkb_symbols \"evkbd\" {\n");
    for (index, symbol) in symbols.iter().enumerate() {
        out.push_str(&format!("key <K{index}> {{ [ {} ] }};\n", keysym(*symbol)));
    }
    out.push_str("};\n};\n");
    out
}

fn memfd(text: &str) -> Result<OwnedFd, Trouble> {
    let raw = unsafe { libc::memfd_create(c"evkbd-keymap".as_ptr(), libc::MFD_CLOEXEC) };
    if raw < 0 {
        return Err(Trouble::Memory(io::Error::last_os_error()));
    }
    let mut file = unsafe { File::from_raw_fd(raw) };
    file.write_all(text.as_bytes()).and_then(|()| file.write_all(&[0])).map_err(Trouble::Memory)?;
    Ok(OwnedFd::from(file))
}

pub fn type_text(text: &str) -> Result<(), Trouble> {
    let connection = Connection::connect_to_env().map_err(|_| Trouble::NoDisplay)?;
    let (globals, mut queue) = registry_queue_init::<Quiet>(&connection).map_err(|e| Trouble::Lost(e.to_string()))?;
    let handle = queue.handle();
    let seat: WlSeat = globals.bind(&handle, 1..=1, ()).map_err(|_| Trouble::Unsupported)?;
    let manager: ZwpVirtualKeyboardManagerV1 = globals.bind(&handle, 1..=1, ()).map_err(|_| Trouble::Unsupported)?;
    let keyboard = manager.create_virtual_keyboard(&seat, &handle, ());
    let characters: Vec<char> = text.chars().collect();
    let mut time = 0u32;
    for piece in characters.chunks(KEYS_PER_MAP) {
        let mut symbols: Vec<char> = Vec::new();
        for &character in piece {
            if !symbols.contains(&character) {
                symbols.push(character);
            }
        }
        let map = keymap(&symbols);
        let fd = memfd(&map)?;
        keyboard.keymap(XKB_V1, fd.as_fd(), (map.len() + 1) as u32);
        for &character in piece {
            let code = symbols.iter().position(|&symbol| symbol == character).map_or(0, |at| at as u32 + 1);
            keyboard.key(time, code, 1);
            keyboard.key(time + 1, code, 0);
            time += 2;
        }
        queue.roundtrip(&mut Quiet).map_err(|e| Trouble::Lost(e.to_string()))?;
    }
    keyboard.destroy();
    queue.roundtrip(&mut Quiet).map_err(|e| Trouble::Lost(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keymap_gives_each_character_its_own_key_from_evdev_code_one() {
        let map = keymap(&['п', 'r', '\n']);
        assert!(map.contains("<K0> = 9;") && map.contains("<K2> = 11;"));
        assert!(map.contains("key <K0> { [ U043F ] };"));
        assert!(map.contains("key <K1> { [ U0072 ] };"));
        assert!(map.contains("key <K2> { [ Return ] };"));
        assert!(map.contains("include \"complete\""));
    }
}
