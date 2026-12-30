//! Keyboard injection on Windows: hold-a-key dictation needs to (a) know whether a key is held
//! and (b) write text into whatever window has focus - typed as Unicode "packets" (no keyboard
//! layout assumptions, nothing touched in the clipboard) or pasted with Ctrl+V when an app
//! mishandles typed text.

use std::thread::sleep;
use std::time::Duration;

use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, KEYBDINPUT,
    SendInput, VK_CAPITAL, VK_CONTROL, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6,
    VK_F7, VK_F8, VK_F9, VK_PACKET, VK_RETURN, VK_SCROLL, VK_V, INPUT, INPUT_0, INPUT_KEYBOARD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONASTERISK, MB_OK, MESSAGEBOX_STYLE};

const CF_UNICODETEXT: u32 = 13;

/// Virtual key for a name like "caps", "rctrl", "f10". Right-hand modifiers are the nicest
/// hotkeys: no state-change dings and nothing toggles, unlike Caps Lock.
pub fn key_of(name: &str) -> Result<u16, String> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "caps" | "caps_lock" | "capslock" => VK_CAPITAL,
        "rctrl" | "right_ctrl" | "rightctrl" => 162, // VK_RCONTROL
        "lctrl" | "left_ctrl" => 163,
        "ralt" | "right_alt" | "altgr" => 164, // VK_RMENU
        "lalt" | "left_alt" => 164,
        "rwin" | "right_win" => 92,
        "lwin" | "win" | "left_win" => 91,
        "apps" | "menu" => 93,
        "f1" => VK_F1,
        "f2" => VK_F2,
        "f3" => VK_F3,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f6" => VK_F6,
        "f7" => VK_F7,
        "f8" => VK_F8,
        "f9" => VK_F9,
        "f10" => VK_F10,
        "f11" => VK_F11,
        "f12" => VK_F12,
        "scroll" | "scroll_lock" => VK_SCROLL,
        "insert" | "ins" => 45, // VK_INSERT
        "pause" | "break" => 19, // VK_PAUSE
        other => return Err(format!("unknown key {other} - use rctrl, ralt, win, caps, insert, scroll, f1..f12")),
    })
}

/// True while the key is physically down (polled globally, no hook needed).
pub fn held(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

pub fn caps_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL as i32) as u16) & 1 != 0 }
}

/// Tap Caps Lock, e.g. to undo the flip a push-to-talk tap caused.
pub fn toggle_caps() {
    press(VK_CAPITAL, 0);
    press(VK_CAPITAL, KEYEVENTF_KEYUP);
    sleep(Duration::from_millis(20));
}

fn press(vk: u16, flags: u32) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

fn packet(code: u16, flags: u32) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VK_PACKET, wScan: code, dwFlags: flags | KEYEVENTF_UNICODE, time: 0, dwExtraInfo: 0 },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Type text into the focused window. VK_PACKET takes UTF-16 units, and astral characters
/// (emoji) need the low surrogate flagged as an extended key.
pub fn type_text(s: &str) {
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut i = 0;
    while i < units.len() {
        let hi = units[i];
        let wide = (0xD800..=0xDBFF).contains(&hi) && i + 1 < units.len();
        packet(hi, 0);
        packet(hi, KEYEVENTF_KEYUP);
        if wide {
            let lo = units[i + 1];
            packet(lo, KEYEVENTF_EXTENDEDKEY);
            packet(lo, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
            i += 2;
        } else {
            i += 1;
        }
    }
}

pub fn enter() {
    press(VK_RETURN, 0);
    press(VK_RETURN, KEYEVENTF_KEYUP);
}

fn ctrl_v() {
    press(VK_CONTROL, 0);
    press(VK_V, 0);
    press(VK_V, KEYEVENTF_KEYUP);
    press(VK_CONTROL, KEYEVENTF_KEYUP);
}

/// Put text on the clipboard (it owns the memory afterwards on success).
pub fn set_clipboard_text(s: &str) -> Result<(), String> {
    let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("the clipboard is held by another app".to_string());
        }
        EmptyClipboard();
        let mem = GlobalAlloc(GHND, units.len() * 2);
        if mem.is_null() {
            CloseClipboard();
            return Err("out of memory for the clipboard".to_string());
        }
        let dst = GlobalLock(mem) as *mut u16;
        std::ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len());
        GlobalUnlock(mem);
        if SetClipboardData(CF_UNICODETEXT, mem).is_null() {
            CloseClipboard();
            return Err("SetClipboardData failed".to_string());
        }
        CloseClipboard();
    }
    Ok(())
}

pub fn clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mem = GetClipboardData(CF_UNICODETEXT);
        let out = if mem.is_null() {
            None
        } else {
            let src = GlobalLock(mem) as *const u16;
            let mut len = 0usize;
            while !src.is_null() && *src.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(src, len));
            GlobalUnlock(mem);
            Some(s)
        };
        CloseClipboard();
        out
    }
}

/// Paste into the focused window, then put the previous clipboard back (what HushKey does).
pub fn paste_text(s: &str, restore: bool) -> Result<(), String> {
    let old = if restore { clipboard_text() } else { None };
    set_clipboard_text(s)?;
    ctrl_v();
    sleep(Duration::from_millis(150));
    if let Some(o) = old {
        let _ = set_clipboard_text(&o);
    }
    Ok(())
}

/// Two short cues: capture started, and dictation finished.
pub fn beep_start() {
    unsafe {
        MessageBeep(MESSAGEBOX_STYLE::from(MB_ICONASTERISK));
    }
}

pub fn beep_done() {
    unsafe {
        MessageBeep(MESSAGEBOX_STYLE::from(MB_OK));
    }
}
