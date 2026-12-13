//! SDL-compatible key codes and engine events.
//!
//! ONScripter scripts refer to keys through the SDL 1.2 `SDLK_*` numeric
//! constants (for `checkkey`, `getzxc`, key shortcuts, ...), so the port keeps
//! the same values while mapping them from minifb keys.

pub const SDLK_BACKSPACE: i32 = 8;
pub const SDLK_TAB: i32 = 9;
pub const SDLK_RETURN: i32 = 13;
pub const SDLK_ESCAPE: i32 = 27;
pub const SDLK_SPACE: i32 = 32;
pub const SDLK_DELETE: i32 = 127;

pub const SDLK_UP: i32 = 273;
pub const SDLK_DOWN: i32 = 274;
pub const SDLK_RIGHT: i32 = 275;
pub const SDLK_LEFT: i32 = 276;
pub const SDLK_INSERT: i32 = 277;
pub const SDLK_HOME: i32 = 278;
pub const SDLK_END: i32 = 279;
pub const SDLK_PAGEUP: i32 = 280;
pub const SDLK_PAGEDOWN: i32 = 281;
pub const SDLK_F1: i32 = 282;
pub const SDLK_F2: i32 = 283;
pub const SDLK_F3: i32 = 284;
pub const SDLK_F4: i32 = 285;
pub const SDLK_F5: i32 = 286;
pub const SDLK_F6: i32 = 287;
pub const SDLK_F7: i32 = 288;
pub const SDLK_F8: i32 = 289;
pub const SDLK_F9: i32 = 290;
pub const SDLK_F10: i32 = 291;
pub const SDLK_F11: i32 = 292;
pub const SDLK_F12: i32 = 293;
pub const SDLK_RSHIFT: i32 = 303;
pub const SDLK_LSHIFT: i32 = 304;
pub const SDLK_RCTRL: i32 = 305;
pub const SDLK_LCTRL: i32 = 306;
pub const SDLK_RALT: i32 = 307;
pub const SDLK_LALT: i32 = 308;
pub const SDLK_LAST: i32 = 323;
/// The "no key" value used by `KEYPRESS_NULL`.
pub const KEYPRESS_NULL: i32 = SDLK_LAST + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Quit,
    KeyDown { key: i32, unicode: u32 },
    KeyUp { key: i32 },
    MouseMotion { x: i32, y: i32 },
    MouseButtonDown { x: i32, y: i32, button: MouseButton },
    MouseButtonUp { x: i32, y: i32, button: MouseButton },
    MouseWheel { up: bool },
    WindowResized,
}

/// Returns the printable character for a key on a US keyboard, used for text
/// input and for `KeyDown.unicode`.
pub fn key_to_char(key: i32, shift: bool) -> Option<char> {
    let base = match key {
        SDLK_SPACE => ' ',
        k if (b'0' as i32..=b'9' as i32).contains(&k) => (b'0' + (k - b'0' as i32) as u8) as char,
        k if (b'a' as i32..=b'z' as i32).contains(&k) => (b'a' + (k - b'a' as i32) as u8) as char,
        SDLK_RETURN => '\n',
        SDLK_TAB => '\t',
        _ => return None,
    };
    if shift {
        Some(match base {
            'a'..='z' => base.to_ascii_uppercase(),
            '0' => ')',
            '1' => '!',
            '2' => '@',
            '3' => '#',
            '4' => '$',
            '5' => '%',
            '6' => '^',
            '7' => '&',
            '8' => '*',
            '9' => '(',
            c => c,
        })
    } else {
        Some(base)
    }
}

/// Maps a minifb key to its SDL 1.2 key code.
pub fn map_minifb_key(key: minifb::Key) -> Option<i32> {
    use minifb::Key as K;
    Some(match key {
        K::Key0 => b'0' as i32,
        K::Key1 => b'1' as i32,
        K::Key2 => b'2' as i32,
        K::Key3 => b'3' as i32,
        K::Key4 => b'4' as i32,
        K::Key5 => b'5' as i32,
        K::Key6 => b'6' as i32,
        K::Key7 => b'7' as i32,
        K::Key8 => b'8' as i32,
        K::Key9 => b'9' as i32,
        K::A => b'a' as i32,
        K::B => b'b' as i32,
        K::C => b'c' as i32,
        K::D => b'd' as i32,
        K::E => b'e' as i32,
        K::F => b'f' as i32,
        K::G => b'g' as i32,
        K::H => b'h' as i32,
        K::I => b'i' as i32,
        K::J => b'j' as i32,
        K::K => b'k' as i32,
        K::L => b'l' as i32,
        K::M => b'm' as i32,
        K::N => b'n' as i32,
        K::O => b'o' as i32,
        K::P => b'p' as i32,
        K::Q => b'q' as i32,
        K::R => b'r' as i32,
        K::S => b's' as i32,
        K::T => b't' as i32,
        K::U => b'u' as i32,
        K::V => b'v' as i32,
        K::W => b'w' as i32,
        K::X => b'x' as i32,
        K::Y => b'y' as i32,
        K::Z => b'z' as i32,
        K::F1 => SDLK_F1,
        K::F2 => SDLK_F2,
        K::F3 => SDLK_F3,
        K::F4 => SDLK_F4,
        K::F5 => SDLK_F5,
        K::F6 => SDLK_F6,
        K::F7 => SDLK_F7,
        K::F8 => SDLK_F8,
        K::F9 => SDLK_F9,
        K::F10 => SDLK_F10,
        K::F11 => SDLK_F11,
        K::F12 => SDLK_F12,
        K::Down => SDLK_DOWN,
        K::Left => SDLK_LEFT,
        K::Right => SDLK_RIGHT,
        K::Up => SDLK_UP,
        K::Backspace => SDLK_BACKSPACE,
        K::Delete => SDLK_DELETE,
        K::End => SDLK_END,
        K::Enter => SDLK_RETURN,
        K::Escape => SDLK_ESCAPE,
        K::Home => SDLK_HOME,
        K::Insert => SDLK_INSERT,
        K::PageDown => SDLK_PAGEDOWN,
        K::PageUp => SDLK_PAGEUP,
        K::Space => SDLK_SPACE,
        K::Tab => SDLK_TAB,
        K::LeftShift => SDLK_LSHIFT,
        K::RightShift => SDLK_RSHIFT,
        K::LeftCtrl => SDLK_LCTRL,
        K::RightCtrl => SDLK_RCTRL,
        K::LeftAlt => SDLK_LALT,
        K::RightAlt => SDLK_RALT,
        _ => return None,
    })
}
