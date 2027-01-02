use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// Represents a modifier key combination (e.g. Ctrl+1, Alt+F2)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCombo {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    pub key: KeyCode,
}

impl KeyCombo {
    pub fn single(key: KeyCode) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        }
    }

    pub fn unbound() -> Self {
        Self::single(KeyCode::None)
    }

    pub fn is_unbound(&self) -> bool {
        self.key == KeyCode::None
    }

    pub fn ctrl(key: KeyCode) -> Self {
        Self {
            ctrl: true,
            shift: false,
            alt: false,
            key,
        }
    }

    pub fn display(&self) -> String {
        if self.is_unbound() {
            return "—".to_string();
        }
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        let k = self.key.display();
        if !parts.is_empty() {
            format!("{}+{}", parts.join("+"), k)
        } else {
            k.to_string()
        }
    }

    pub fn matches(&self, vk: u32, ctrl: bool, shift: bool, alt: bool) -> bool {
        if self.is_unbound() {
            return false;
        }
        self.key.matches_vk(vk)
            && self.ctrl == ctrl
            && self.shift == shift
            && self.alt == alt
    }
}

/// Supported keyboard keys and mouse buttons for triggers and macro actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    // Letters
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    // Digits
    Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9,
    // Function keys
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    // Macro keys M1-M10 (standard F13-F22 VK range)
    M1, M2, M3, M4, M5, M6, M7, M8, M9, M10,
    // Modifiers (distinguishes Left/Right + Apps/Menu key #10)
    LShift, RShift, Shift,
    LCtrl, RCtrl, Ctrl,
    LAlt, RAlt, Alt,
    Win, RWin, Apps,
    // Navigation & Control
    Space, Tab, Enter, Escape, Backspace,
    Insert, Delete, Home, End, PageUp, PageDown,
    Up, Down, Left, Right,
    CapsLock, NumLock, ScrollLock, Pause, PrintScreen,
    // Punctuation
    Minus, Equal, BracketLeft, BracketRight, Backslash,
    Semicolon, Quote, Comma, Period, Slash, Grave,
    // Numpad
    Numpad0, Numpad1, Numpad2, Numpad3, Numpad4,
    Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    NumpadAdd, NumpadSub, NumpadMul, NumpadDiv, NumpadDecimal,
    // Mouse buttons & scroll wheel (4 directions)
    MouseLeft, MouseRight, MouseMiddle, MouseX1, MouseX2,
    ScrollUp, ScrollDown, ScrollLeft, ScrollRight,
    // Unbound / blank trigger key
    None,
    // Raw fallback for any exotic VK code
    RawVk(u32),
}

impl KeyCode {
    pub fn to_vk(self) -> u32 {
        match self {
            KeyCode::A => 0x41, KeyCode::B => 0x42, KeyCode::C => 0x43, KeyCode::D => 0x44,
            KeyCode::E => 0x45, KeyCode::F => 0x46, KeyCode::G => 0x47, KeyCode::H => 0x48,
            KeyCode::I => 0x49, KeyCode::J => 0x4A, KeyCode::K => 0x4B, KeyCode::L => 0x4C,
            KeyCode::M => 0x4D, KeyCode::N => 0x4E, KeyCode::O => 0x4F, KeyCode::P => 0x50,
            KeyCode::Q => 0x51, KeyCode::R => 0x52, KeyCode::S => 0x53, KeyCode::T => 0x54,
            KeyCode::U => 0x55, KeyCode::V => 0x56, KeyCode::W => 0x57, KeyCode::X => 0x58,
            KeyCode::Y => 0x59, KeyCode::Z => 0x5A,
            KeyCode::Num0 => 0x30, KeyCode::Num1 => 0x31, KeyCode::Num2 => 0x32,
            KeyCode::Num3 => 0x33, KeyCode::Num4 => 0x34, KeyCode::Num5 => 0x35,
            KeyCode::Num6 => 0x36, KeyCode::Num7 => 0x37, KeyCode::Num8 => 0x38,
            KeyCode::Num9 => 0x39,
            KeyCode::F1 => VK_F1 as u32, KeyCode::F2 => VK_F2 as u32,
            KeyCode::F3 => VK_F3 as u32, KeyCode::F4 => VK_F4 as u32,
            KeyCode::F5 => VK_F5 as u32, KeyCode::F6 => VK_F6 as u32,
            KeyCode::F7 => VK_F7 as u32, KeyCode::F8 => VK_F8 as u32,
            KeyCode::F9 => VK_F9 as u32, KeyCode::F10 => VK_F10 as u32,
            KeyCode::F11 => VK_F11 as u32, KeyCode::F12 => VK_F12 as u32,
            KeyCode::M1 => VK_F13 as u32, KeyCode::M2 => VK_F14 as u32,
            KeyCode::M3 => VK_F15 as u32, KeyCode::M4 => VK_F16 as u32,
            KeyCode::M5 => VK_F17 as u32, KeyCode::M6 => VK_F18 as u32,
            KeyCode::M7 => VK_F19 as u32, KeyCode::M8 => VK_F20 as u32,
            KeyCode::M9 => VK_F21 as u32, KeyCode::M10 => VK_F22 as u32,
            KeyCode::LShift => VK_LSHIFT as u32, KeyCode::RShift => VK_RSHIFT as u32,
            KeyCode::Shift => VK_SHIFT as u32,
            KeyCode::LCtrl => VK_LCONTROL as u32, KeyCode::RCtrl => VK_RCONTROL as u32,
            KeyCode::Ctrl => VK_CONTROL as u32,
            KeyCode::LAlt => VK_LMENU as u32, KeyCode::RAlt => VK_RMENU as u32,
            KeyCode::Alt => VK_MENU as u32,
            KeyCode::Win => VK_LWIN as u32,
            KeyCode::RWin => VK_RWIN as u32,
            KeyCode::Apps => VK_APPS as u32,
            KeyCode::Space => VK_SPACE as u32, KeyCode::Tab => VK_TAB as u32,
            KeyCode::Enter => VK_RETURN as u32, KeyCode::Escape => VK_ESCAPE as u32,
            KeyCode::Backspace => VK_BACK as u32,
            KeyCode::Insert => VK_INSERT as u32, KeyCode::Delete => VK_DELETE as u32,
            KeyCode::Home => VK_HOME as u32, KeyCode::End => VK_END as u32,
            KeyCode::PageUp => VK_PRIOR as u32, KeyCode::PageDown => VK_NEXT as u32,
            KeyCode::Up => VK_UP as u32, KeyCode::Down => VK_DOWN as u32,
            KeyCode::Left => VK_LEFT as u32, KeyCode::Right => VK_RIGHT as u32,
            KeyCode::CapsLock => VK_CAPITAL as u32, KeyCode::NumLock => VK_NUMLOCK as u32,
            KeyCode::ScrollLock => VK_SCROLL as u32, KeyCode::Pause => VK_PAUSE as u32,
            KeyCode::PrintScreen => VK_SNAPSHOT as u32,
            KeyCode::Minus => 0xBD, KeyCode::Equal => 0xBB,
            KeyCode::BracketLeft => 0xDB, KeyCode::BracketRight => 0xDD,
            KeyCode::Backslash => 0xDC, KeyCode::Semicolon => 0xBA,
            KeyCode::Quote => 0xDE, KeyCode::Comma => 0xBC,
            KeyCode::Period => 0xBE, KeyCode::Slash => 0xBF, KeyCode::Grave => 0xC0,
            KeyCode::Numpad0 => VK_NUMPAD0 as u32, KeyCode::Numpad1 => VK_NUMPAD1 as u32,
            KeyCode::Numpad2 => VK_NUMPAD2 as u32, KeyCode::Numpad3 => VK_NUMPAD3 as u32,
            KeyCode::Numpad4 => VK_NUMPAD4 as u32, KeyCode::Numpad5 => VK_NUMPAD5 as u32,
            KeyCode::Numpad6 => VK_NUMPAD6 as u32, KeyCode::Numpad7 => VK_NUMPAD7 as u32,
            KeyCode::Numpad8 => VK_NUMPAD8 as u32, KeyCode::Numpad9 => VK_NUMPAD9 as u32,
            KeyCode::NumpadAdd => VK_ADD as u32, KeyCode::NumpadSub => VK_SUBTRACT as u32,
            KeyCode::NumpadMul => VK_MULTIPLY as u32, KeyCode::NumpadDiv => VK_DIVIDE as u32,
            KeyCode::NumpadDecimal => VK_DECIMAL as u32,
            KeyCode::MouseLeft => VK_LBUTTON as u32,
            KeyCode::MouseRight => VK_RBUTTON as u32,
            KeyCode::MouseMiddle => VK_MBUTTON as u32,
            KeyCode::MouseX1 => VK_XBUTTON1 as u32,
            KeyCode::MouseX2 => VK_XBUTTON2 as u32,
            KeyCode::ScrollUp => 0x0901,
            KeyCode::ScrollDown => 0x0902,
            KeyCode::ScrollLeft => 0x0903,
            KeyCode::ScrollRight => 0x0904,
            KeyCode::None => 0,
            KeyCode::RawVk(vk) => vk,
        }
    }

    pub fn from_vk(vk: u32) -> Self {
        match vk {
            0x41 => KeyCode::A, 0x42 => KeyCode::B, 0x43 => KeyCode::C, 0x44 => KeyCode::D,
            0x45 => KeyCode::E, 0x46 => KeyCode::F, 0x47 => KeyCode::G, 0x48 => KeyCode::H,
            0x49 => KeyCode::I, 0x4A => KeyCode::J, 0x4B => KeyCode::K, 0x4C => KeyCode::L,
            0x4D => KeyCode::M, 0x4E => KeyCode::N, 0x4F => KeyCode::O, 0x50 => KeyCode::P,
            0x51 => KeyCode::Q, 0x52 => KeyCode::R, 0x53 => KeyCode::S, 0x54 => KeyCode::T,
            0x55 => KeyCode::U, 0x56 => KeyCode::V, 0x57 => KeyCode::W, 0x58 => KeyCode::X,
            0x59 => KeyCode::Y, 0x5A => KeyCode::Z,
            0x30 => KeyCode::Num0, 0x31 => KeyCode::Num1, 0x32 => KeyCode::Num2,
            0x33 => KeyCode::Num3, 0x34 => KeyCode::Num4, 0x35 => KeyCode::Num5,
            0x36 => KeyCode::Num6, 0x37 => KeyCode::Num7, 0x38 => KeyCode::Num8,
            0x39 => KeyCode::Num9,
            x if x == VK_F1 as u32 => KeyCode::F1,
            x if x == VK_F2 as u32 => KeyCode::F2,
            x if x == VK_F3 as u32 => KeyCode::F3,
            x if x == VK_F4 as u32 => KeyCode::F4,
            x if x == VK_F5 as u32 => KeyCode::F5,
            x if x == VK_F6 as u32 => KeyCode::F6,
            x if x == VK_F7 as u32 => KeyCode::F7,
            x if x == VK_F8 as u32 => KeyCode::F8,
            x if x == VK_F9 as u32 => KeyCode::F9,
            x if x == VK_F10 as u32 => KeyCode::F10,
            x if x == VK_F11 as u32 => KeyCode::F11,
            x if x == VK_F12 as u32 => KeyCode::F12,
            x if x == VK_F13 as u32 => KeyCode::M1,
            x if x == VK_F14 as u32 => KeyCode::M2,
            x if x == VK_F15 as u32 => KeyCode::M3,
            x if x == VK_F16 as u32 => KeyCode::M4,
            x if x == VK_F17 as u32 => KeyCode::M5,
            x if x == VK_F18 as u32 => KeyCode::M6,
            x if x == VK_F19 as u32 => KeyCode::M7,
            x if x == VK_F20 as u32 => KeyCode::M8,
            x if x == VK_F21 as u32 => KeyCode::M9,
            x if x == VK_F22 as u32 => KeyCode::M10,
            x if x == VK_LSHIFT as u32 => KeyCode::LShift,
            x if x == VK_RSHIFT as u32 => KeyCode::RShift,
            x if x == VK_SHIFT as u32 => KeyCode::Shift,
            x if x == VK_LCONTROL as u32 => KeyCode::LCtrl,
            x if x == VK_RCONTROL as u32 => KeyCode::RCtrl,
            x if x == VK_CONTROL as u32 => KeyCode::Ctrl,
            x if x == VK_LMENU as u32 => KeyCode::LAlt,
            x if x == VK_RMENU as u32 => KeyCode::RAlt,
            x if x == VK_MENU as u32 => KeyCode::Alt,
            x if x == VK_LWIN as u32 => KeyCode::Win,
            x if x == VK_RWIN as u32 => KeyCode::RWin,
            x if x == VK_APPS as u32 => KeyCode::Apps,
            x if x == VK_SPACE as u32 => KeyCode::Space,
            x if x == VK_TAB as u32 => KeyCode::Tab,
            x if x == VK_RETURN as u32 => KeyCode::Enter,
            x if x == VK_ESCAPE as u32 => KeyCode::Escape,
            x if x == VK_BACK as u32 => KeyCode::Backspace,
            x if x == VK_INSERT as u32 => KeyCode::Insert,
            x if x == VK_DELETE as u32 => KeyCode::Delete,
            x if x == VK_HOME as u32 => KeyCode::Home,
            x if x == VK_END as u32 => KeyCode::End,
            x if x == VK_PRIOR as u32 => KeyCode::PageUp,
            x if x == VK_NEXT as u32 => KeyCode::PageDown,
            x if x == VK_UP as u32 => KeyCode::Up,
            x if x == VK_DOWN as u32 => KeyCode::Down,
            x if x == VK_LEFT as u32 => KeyCode::Left,
            x if x == VK_RIGHT as u32 => KeyCode::Right,
            x if x == VK_CAPITAL as u32 => KeyCode::CapsLock,
            x if x == VK_NUMLOCK as u32 => KeyCode::NumLock,
            x if x == VK_SCROLL as u32 => KeyCode::ScrollLock,
            x if x == VK_PAUSE as u32 => KeyCode::Pause,
            x if x == VK_SNAPSHOT as u32 => KeyCode::PrintScreen,
            0xBD => KeyCode::Minus, 0xBB => KeyCode::Equal,
            0xDB => KeyCode::BracketLeft, 0xDD => KeyCode::BracketRight,
            0xDC => KeyCode::Backslash, 0xBA => KeyCode::Semicolon,
            0xDE => KeyCode::Quote, 0xBC => KeyCode::Comma,
            0xBE => KeyCode::Period, 0xBF => KeyCode::Slash, 0xC0 => KeyCode::Grave,
            x if x == VK_NUMPAD0 as u32 => KeyCode::Numpad0,
            x if x == VK_NUMPAD1 as u32 => KeyCode::Numpad1,
            x if x == VK_NUMPAD2 as u32 => KeyCode::Numpad2,
            x if x == VK_NUMPAD3 as u32 => KeyCode::Numpad3,
            x if x == VK_NUMPAD4 as u32 => KeyCode::Numpad4,
            x if x == VK_NUMPAD5 as u32 => KeyCode::Numpad5,
            x if x == VK_NUMPAD6 as u32 => KeyCode::Numpad6,
            x if x == VK_NUMPAD7 as u32 => KeyCode::Numpad7,
            x if x == VK_NUMPAD8 as u32 => KeyCode::Numpad8,
            x if x == VK_NUMPAD9 as u32 => KeyCode::Numpad9,
            x if x == VK_ADD as u32 => KeyCode::NumpadAdd,
            x if x == VK_SUBTRACT as u32 => KeyCode::NumpadSub,
            x if x == VK_MULTIPLY as u32 => KeyCode::NumpadMul,
            x if x == VK_DIVIDE as u32 => KeyCode::NumpadDiv,
            x if x == VK_DECIMAL as u32 => KeyCode::NumpadDecimal,
            x if x == VK_LBUTTON as u32 => KeyCode::MouseLeft,
            x if x == VK_RBUTTON as u32 => KeyCode::MouseRight,
            x if x == VK_MBUTTON as u32 => KeyCode::MouseMiddle,
            x if x == VK_XBUTTON1 as u32 => KeyCode::MouseX1,
            x if x == VK_XBUTTON2 as u32 => KeyCode::MouseX2,
            other => KeyCode::RawVk(other),
        }
    }

    pub fn is_scroll(self) -> bool {
        matches!(
            self,
            KeyCode::ScrollUp | KeyCode::ScrollDown | KeyCode::ScrollLeft | KeyCode::ScrollRight
        )
    }

    pub fn is_mouse(self) -> bool {
        matches!(
            self,
            KeyCode::MouseLeft
                | KeyCode::MouseRight
                | KeyCode::MouseMiddle
                | KeyCode::MouseX1
                | KeyCode::MouseX2
        )
    }

    /// Matches a physical VK code: generic Shift/Ctrl/Alt match either side; L/R variants match exact side (#10)
    pub fn matches_vk(self, vk: u32) -> bool {
        match self {
            KeyCode::None => false,
            KeyCode::Shift => {
                vk == VK_SHIFT as u32 || vk == VK_LSHIFT as u32 || vk == VK_RSHIFT as u32
            }
            KeyCode::Ctrl => {
                vk == VK_CONTROL as u32 || vk == VK_LCONTROL as u32 || vk == VK_RCONTROL as u32
            }
            KeyCode::Alt => {
                vk == VK_MENU as u32 || vk == VK_LMENU as u32 || vk == VK_RMENU as u32
            }
            other => other.to_vk() == vk,
        }
    }

    pub fn is_extended(self) -> bool {
        matches!(
            self,
            KeyCode::Insert
                | KeyCode::Delete
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::RAlt
                | KeyCode::RCtrl
                | KeyCode::RShift
                | KeyCode::Win
                | KeyCode::RWin
                | KeyCode::Apps
                | KeyCode::NumLock
                | KeyCode::NumpadDiv
            | KeyCode::NumpadDecimal
        )
    }

    pub fn display(self) -> String {
        match self {
            KeyCode::A => "A".into(), KeyCode::B => "B".into(), KeyCode::C => "C".into(),
            KeyCode::D => "D".into(), KeyCode::E => "E".into(), KeyCode::F => "F".into(),
            KeyCode::G => "G".into(), KeyCode::H => "H".into(), KeyCode::I => "I".into(),
            KeyCode::J => "J".into(), KeyCode::K => "K".into(), KeyCode::L => "L".into(),
            KeyCode::M => "M".into(), KeyCode::N => "N".into(), KeyCode::O => "O".into(),
            KeyCode::P => "P".into(), KeyCode::Q => "Q".into(), KeyCode::R => "R".into(),
            KeyCode::S => "S".into(), KeyCode::T => "T".into(), KeyCode::U => "U".into(),
            KeyCode::V => "V".into(), KeyCode::W => "W".into(), KeyCode::X => "X".into(),
            KeyCode::Y => "Y".into(), KeyCode::Z => "Z".into(),
            KeyCode::Num0 => "0".into(), KeyCode::Num1 => "1".into(), KeyCode::Num2 => "2".into(),
            KeyCode::Num3 => "3".into(), KeyCode::Num4 => "4".into(), KeyCode::Num5 => "5".into(),
            KeyCode::Num6 => "6".into(), KeyCode::Num7 => "7".into(), KeyCode::Num8 => "8".into(),
            KeyCode::Num9 => "9".into(),
            KeyCode::F1 => "F1".into(), KeyCode::F2 => "F2".into(), KeyCode::F3 => "F3".into(),
            KeyCode::F4 => "F4".into(), KeyCode::F5 => "F5".into(), KeyCode::F6 => "F6".into(),
            KeyCode::F7 => "F7".into(), KeyCode::F8 => "F8".into(), KeyCode::F9 => "F9".into(),
            KeyCode::F10 => "F10".into(), KeyCode::F11 => "F11".into(), KeyCode::F12 => "F12".into(),
            KeyCode::M1 => "M1".into(), KeyCode::M2 => "M2".into(), KeyCode::M3 => "M3".into(),
            KeyCode::M4 => "M4".into(), KeyCode::M5 => "M5".into(), KeyCode::M6 => "M6".into(),
            KeyCode::M7 => "M7".into(), KeyCode::M8 => "M8".into(), KeyCode::M9 => "M9".into(),
            KeyCode::M10 => "M10".into(),
            KeyCode::LShift => "LShift".into(), KeyCode::RShift => "RShift".into(), KeyCode::Shift => "Shift".into(),
            KeyCode::LCtrl => "LCtrl".into(), KeyCode::RCtrl => "RCtrl".into(), KeyCode::Ctrl => "Ctrl".into(),
            KeyCode::LAlt => "LAlt".into(), KeyCode::RAlt => "RAlt".into(), KeyCode::Alt => "Alt".into(),
            KeyCode::Win => "LWin".into(), KeyCode::RWin => "RWin".into(),
            KeyCode::Apps => "文件鍵".into(),
            KeyCode::Space => "Space".into(), KeyCode::Tab => "Tab".into(),
            KeyCode::Enter => "Enter".into(), KeyCode::Escape => "Esc".into(),
            KeyCode::Backspace => "Backspace".into(),
            KeyCode::Insert => "Insert".into(), KeyCode::Delete => "Delete".into(),
            KeyCode::Home => "Home".into(), KeyCode::End => "End".into(),
            KeyCode::PageUp => "PageUp".into(), KeyCode::PageDown => "PageDown".into(),
            KeyCode::Up => "Up".into(), KeyCode::Down => "Down".into(),
            KeyCode::Left => "Left".into(), KeyCode::Right => "Right".into(),
            KeyCode::CapsLock => "CapsLock".into(), KeyCode::NumLock => "NumLock".into(),
            KeyCode::ScrollLock => "ScrollLock".into(), KeyCode::Pause => "Pause".into(),
            KeyCode::PrintScreen => "PrtSc".into(),
            KeyCode::Minus => "-".into(), KeyCode::Equal => "=".into(),
            KeyCode::BracketLeft => "[".into(), KeyCode::BracketRight => "]".into(),
            KeyCode::Backslash => "\\".into(), KeyCode::Semicolon => ";".into(),
            KeyCode::Quote => "'".into(), KeyCode::Comma => ",".into(),
            KeyCode::Period => ".".into(), KeyCode::Slash => "/".into(), KeyCode::Grave => "`".into(),
            KeyCode::Numpad0 => "Num0".into(), KeyCode::Numpad1 => "Num1".into(),
            KeyCode::Numpad2 => "Num2".into(), KeyCode::Numpad3 => "Num3".into(),
            KeyCode::Numpad4 => "Num4".into(), KeyCode::Numpad5 => "Num5".into(),
            KeyCode::Numpad6 => "Num6".into(), KeyCode::Numpad7 => "Num7".into(),
            KeyCode::Numpad8 => "Num8".into(), KeyCode::Numpad9 => "Num9".into(),
            KeyCode::NumpadAdd => "Num+".into(), KeyCode::NumpadSub => "Num-".into(),
            KeyCode::NumpadMul => "Num*".into(), KeyCode::NumpadDiv => "Num/".into(),
            KeyCode::NumpadDecimal => "Num.".into(),
            KeyCode::MouseLeft => "Mouse Left".into(),
            KeyCode::MouseRight => "Mouse Right".into(),
            KeyCode::MouseMiddle => "Mouse Mid".into(),
            KeyCode::MouseX1 => "Mouse X1".into(),
            KeyCode::MouseX2 => "Mouse X2".into(),
            KeyCode::ScrollUp => "滾輪上".into(),
            KeyCode::ScrollDown => "滾輪下".into(),
            KeyCode::ScrollLeft => "滾輪左".into(),
            KeyCode::ScrollRight => "滾輪右".into(),
            KeyCode::None => "—".into(),
            KeyCode::RawVk(vk) => format!("VK_{:02X}", vk),
        }
    }

    pub fn common_list() -> &'static [KeyCode] {
        &[
            KeyCode::A, KeyCode::B, KeyCode::C, KeyCode::D, KeyCode::E, KeyCode::F, KeyCode::G,
            KeyCode::H, KeyCode::I, KeyCode::J, KeyCode::K, KeyCode::L, KeyCode::M, KeyCode::N,
            KeyCode::O, KeyCode::P, KeyCode::Q, KeyCode::R, KeyCode::S, KeyCode::T, KeyCode::U,
            KeyCode::V, KeyCode::W, KeyCode::X, KeyCode::Y, KeyCode::Z,
            KeyCode::Num0, KeyCode::Num1, KeyCode::Num2, KeyCode::Num3, KeyCode::Num4,
            KeyCode::Num5, KeyCode::Num6, KeyCode::Num7, KeyCode::Num8, KeyCode::Num9,
            KeyCode::Space, KeyCode::Shift, KeyCode::Ctrl, KeyCode::Alt, KeyCode::Tab, KeyCode::Enter,
            KeyCode::End, KeyCode::Home, KeyCode::Insert, KeyCode::Delete, KeyCode::PageUp, KeyCode::PageDown,
            KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right,
            KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6,
            KeyCode::F7, KeyCode::F8, KeyCode::F9, KeyCode::F10, KeyCode::F11, KeyCode::F12,
            KeyCode::MouseLeft, KeyCode::MouseRight, KeyCode::MouseMiddle, KeyCode::MouseX1, KeyCode::MouseX2,
            KeyCode::Grave, KeyCode::Pause, KeyCode::Escape,
        ]
    }
}
