use crate::{
    draw::{r, R},
    library::Game,
    wide,
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Playtime,
    Sessions,
    Artwork,
}
pub struct Editor {
    pub field: Field,
    pub value: String,
    pub error: Option<&'static str>,
}
impl Editor {
    pub fn new(field: Field, game: &Game) -> Self {
        let rec = &game.record;
        let value = match field {
            Field::Name => game.display().to_owned(),
            Field::Playtime => format!(
                "{}:{:02}:{:02}",
                rec.seconds / 3600,
                rec.seconds / 60 % 60,
                rec.seconds % 60
            ),
            Field::Sessions => rec.sessions.to_string(),
            Field::Artwork => rec.artwork_title.clone(),
        };
        Self {
            field,
            value,
            error: None,
        }
    }
    pub fn apply(&self, g: &mut Game) -> Result<(), &'static str> {
        let value = self.value.trim();
        if value.chars().any(char::is_control) {
            return Err("Use one line of text.");
        }
        match self.field {
            Field::Name => {
                g.record.alias = if value == g.name {
                    String::new()
                } else {
                    value.to_owned()
                }
            }
            Field::Playtime => {
                g.record.seconds = parse_time(value)
                    .ok_or("Use hours:minutes, like 12:30, or decimal hours, like 12.5.")?
            }
            Field::Sessions => {
                g.record.sessions = value
                    .parse()
                    .map_err(|_| "Enter a whole number from 0 to 4,294,967,295.")?
            }
            Field::Artwork => g.record.artwork_title = value.to_owned(),
        }
        Ok(())
    }
}
fn parse_time(value: &str) -> Option<u64> {
    if value.contains(':') {
        let mut parts = value.split(':');
        let hours: u64 = parts.next()?.parse().ok()?;
        let minutes: u64 = parts.next()?.parse().ok()?;
        let seconds: u64 = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() || minutes > 59 || seconds > 59 {
            return None;
        }
        hours.checked_mul(3600)?.checked_add(minutes * 60 + seconds)
    } else {
        if !value.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let seconds = (value.parse::<f64>().ok()? * 3600.).round();
        (seconds < u64::MAX as f64).then_some(seconds as u64)
    }
}

pub fn panel(w: i32, h: i32) -> R {
    r(w / 2 - 262, h / 2 - 150, 524, 300)
}
pub fn input(w: i32, h: i32) -> R {
    let p = panel(w, h);
    r(p.x + 30, p.y + 106, p.w - 60, 46)
}

// A real Windows edit control supplies IME, paste, selection, caret, and undo.
// Its parent draws the surrounding dialog and owns focus outside edits.
#[derive(Default)]
pub struct NativeInput {
    pub handle: HWND,
    font: HFONT,
    height: i32,
}
impl NativeInput {
    pub fn text(&self) -> String {
        let mut buf = [0u16; 257];
        unsafe {
            let n = GetWindowTextW(self.handle, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
    pub fn show(&mut self, parent: HWND, value: &str, rect: R, scale: f32, light: bool) {
        let px = |v: i32| (v as f32 * scale).round() as i32;
        unsafe {
            let first = self.handle.is_null();
            if first {
                self.handle = CreateWindowExW(
                    0,
                    wide("EDIT").as_ptr(),
                    wide(value).as_ptr(),
                    WS_CHILD | ES_AUTOHSCROLL as u32,
                    0,
                    0,
                    0,
                    0,
                    parent,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if self.handle.is_null() {
                    return;
                }
                SetWindowLongPtrW(self.handle, GWLP_USERDATA, light as isize);
                SendMessageW(self.handle, 0x00C5, 256, 0); // EM_LIMITTEXT
            }
            let height = px(17);
            if self.height != height {
                let font = CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    wide("Segoe UI").as_ptr(),
                );
                SendMessageW(self.handle, WM_SETFONT, font as usize, 1);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = font;
                self.height = height;
            }
            SetWindowPos(
                self.handle,
                null_mut(),
                px(rect.x + 13),
                px(rect.y + 11),
                px(rect.w - 26),
                px(25),
                SWP_SHOWWINDOW | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if first {
                SetFocus(self.handle);
                self.select_all()
            }
        }
    }
    pub fn select_all(&self) {
        unsafe {
            SendMessageW(self.handle, 0x00B1, 0, -1);
        }
    } // EM_SETSEL
    pub fn close(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                DestroyWindow(self.handle);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.handle = null_mut();
                self.font = null_mut();
                self.height = 0;
            }
        }
    }
}
impl Drop for NativeInput {
    fn drop(&mut self) {
        self.close()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_hours_and_bounds() {
        assert_eq!(parse_time("12:30"), Some(45000));
        assert_eq!(parse_time("12.5"), Some(45000));
        assert_eq!(parse_time("0:02:09"), Some(129));
        assert_eq!(parse_time("0"), Some(0));
        for s in [
            "-2",
            "1:60",
            "00:00:61",
            "1:2:3:4",
            "NaN",
            "inf",
            "12:",
            "18446744073709551615:00",
        ] {
            assert_eq!(parse_time(s), None);
        }
    }
}
