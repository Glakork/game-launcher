//! One-shot animation deadlines. The UI thread sleeps on the message queue
//! between frames and uses a normal blocking GetMessage when nothing moves.
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::Threading::*, UI::WindowsAndMessaging::*,
};

pub struct FrameClock {
    timer: HANDLE,
    period: Duration,
    due: Option<Instant>,
}

impl FrameClock {
    pub fn new(hwnd: HWND) -> Self {
        let timer = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        let mut clock = Self {
            timer,
            period: Duration::ZERO,
            due: None,
        };
        clock.refresh(hwnd);
        clock
    }

    pub fn refresh(&mut self, hwnd: HWND) {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let hz = unsafe {
            let display = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(display, &mut info.monitorInfo) != 0
                && EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
                    != 0
                && mode.dmDisplayFrequency > 1
            {
                mode.dmDisplayFrequency.clamp(30, 240)
            } else {
                60
            }
        };
        self.period = Duration::from_secs_f64(1. / hz as f64);
    }

    pub fn pending(&self) -> bool {
        self.due.is_some()
    }

    pub fn stop(&mut self) {
        if self.due.take().is_some() && !self.timer.is_null() {
            unsafe {
                CancelWaitableTimer(self.timer);
            }
        }
    }

    pub fn schedule(&mut self, start: Instant) {
        // Preserve cadence through small wake-up delays. A slow frame skips
        // its missed deadline instead of building a queue of stale frames.
        let anchor = self.due.filter(|&d| d <= start).unwrap_or(start);
        self.due = Some((anchor + self.period).max(Instant::now()));
    }

    pub fn message(
        &self,
        hwnd: HWND,
        msg: &mut MSG,
        damage: impl FnOnce() -> Option<RECT>,
    ) -> bool {
        unsafe {
            if let Some(deadline) = self.due {
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    // A negative due time is relative, in 100 ns units.
                    let ticks = -(left.as_nanos().div_ceil(100) as i64);
                    let armed = !self.timer.is_null()
                        && SetWaitableTimer(self.timer, &ticks, 0, None, null(), 0) != 0;
                    // Older Windows builds can still wait on input with a timeout.
                    let timeout = if armed {
                        INFINITE
                    } else {
                        left.as_micros().div_ceil(1000) as u32
                    };
                    let count = u32::from(armed);
                    let wake = MsgWaitForMultipleObjectsEx(
                        count,
                        &self.timer,
                        timeout,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    );
                    if wake != WAIT_OBJECT_0 + count {
                        break;
                    }
                    if PeekMessageW(msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        return msg.message != WM_QUIT;
                    }
                }
                let rect = damage();
                InvalidateRect(hwnd, rect.as_ref().map_or(null(), std::ptr::from_ref), 0);
            }
            GetMessageW(msg, null_mut(), 0, 0) > 0
        }
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        if !self.timer.is_null() {
            unsafe {
                CloseHandle(self.timer);
            }
        }
    }
}
