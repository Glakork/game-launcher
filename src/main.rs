#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
#[cfg(test)]
mod diagnostics;
mod draw;
mod editor;
mod frame_clock;
mod library;
mod platform;
mod sky;
mod store;
mod ui;
use app::{Action, App, Page, WAKE};
use draw::{Canvas, Engine, Slide};
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

const CLOSE: u32 = WM_APP + 2;
const GO_BACK: u32 = WM_APP + 3;
const DRAG_ENDED: u32 = WM_APP + 4;
const MOUSE_LEAVE: u32 = 0x02a3;
const APPCOMMAND_BROWSER_BACKWARD: isize = 1;

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_XBUTTONDOWN | WM_XBUTTONUP if (wp >> 16) as u16 == XBUTTON1 => {
            if msg == WM_XBUTTONUP {
                PostMessageW(hwnd, GO_BACK, 0, 0);
            }
            1
        }
        WM_APPCOMMAND if ((lp >> 16) & 0xfff) == APPCOMMAND_BROWSER_BACKWARD => {
            PostMessageW(hwnd, GO_BACK, 0, 0);
            1
        }
        WM_CAPTURECHANGED => {
            PostMessageW(hwnd, DRAG_ENDED, 0, 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_CTLCOLOREDIT => {
            let light = GetWindowLongPtrW(lp as HWND, GWLP_USERDATA) != 0;
            let bg = if light { 0xffffff } else { 0x1c1114 };
            let dc = wp as HDC;
            SetTextColor(dc, if light { 0x2a1719 } else { 0xffffff });
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            GetStockObject(DC_BRUSH) as isize
        }
        WM_CLOSE => {
            PostMessageW(hwnd, CLOSE, 0, 0);
            0
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(lp as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: 812, y: 560 };
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            0
        }
        WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn keyboard(app: &mut App, key: u16, ctrl: bool) {
    use Action::*;
    if key == VK_ESCAPE || key == VK_BROWSER_BACK {
        app.go_back();
        return;
    }
    if app.editor.is_some() || app.custom_art || app.dragging {
        return;
    }
    if app.menu_open() {
        match key {
            VK_APPS => app.act(Dismiss),
            VK_UP => app.menu_key(-1),
            VK_DOWN => app.menu_key(1),
            VK_RETURN if app.hover != Action::None => app.act(app.hover),
            _ => {}
        }
        return;
    }
    match app.page {
        Page::Folder if key == VK_RETURN => app.act(if app.cfg.folders.is_empty() {
            PickFolder
        } else {
            Next
        }),
        Page::Artwork if key == VK_RETURN => app.act(Finish),
        Page::Library => match key {
            VK_APPS | VK_F10 if !app.order.is_empty() => app.act(Options),
            VK_F2 if !app.order.is_empty() => app.act(Begin(editor::Field::Name)),
            0x4b | 0x46 if ctrl => app.act(Search),
            VK_F5 => app.act(Scan),
            VK_RETURN if app.typing => app.typing = false,
            VK_RETURN if !app.order.is_empty() => app.act(Play(app.selected)),
            VK_UP => app.navigate(-(app.cols as i32)),
            VK_DOWN => app.navigate(app.cols as i32),
            VK_LEFT if !app.typing => app.navigate(-1),
            VK_RIGHT if !app.typing => app.navigate(1),
            VK_BACK if app.typing => {
                app.query.pop();
                app.reorder()
            }
            _ => {}
        },
        _ => {}
    }
}

fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let _engine = Engine::start();
        let name = wide("OrbitLibraryWindow");
        let previous = FindWindowW(name.as_ptr(), null());
        if !previous.is_null() {
            ShowWindow(previous, SW_RESTORE);
            SetForegroundWindow(previous);
            return;
        }
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            lpfnWndProc: Some(procedure),
            hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let scale = GetDpiForSystem() as f32 / 96.;
        let mut area = RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0);
        let (sw, sh) = (area.right - area.left, area.bottom - area.top);
        let w = ((1860. * scale) as i32).min(sw - 48);
        let h = ((1230. * scale) as i32).min(sh - 48);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            wide("Orbit").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            area.left + (sw - w) / 2,
            area.top + (sh - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let cfg = match library::Config::load(&library::home().join("library.tsv")) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => {
                MessageBoxW(
                    hwnd,
                    wide(&format!("Cannot open your library. {e}")).as_ptr(),
                    wide("Orbit").as_ptr(),
                    MB_ICONERROR,
                );
                return;
            }
        };
        let mut app = App::new(hwnd, cfg);
        if app.page == Page::Library {
            app.scan()
        }
        let mut theme = 99;
        let mut clock = frame_clock::FrameClock::new(hwnd);
        let mut dirty = true;
        let mut timed = false;
        let mut scale = scale;
        let mut down = Action::None;
        let mut frame: Option<(i32, i32, f32, Canvas)> = None;
        let mut input = editor::NativeInput::default();
        let mut scene = ui::Scene::capture(&app);
        let mut slide: Option<Slide> = None;
        ShowWindow(
            hwnd,
            if app.cfg.maximize {
                SW_MAXIMIZE
            } else {
                SW_SHOW
            },
        );
        let mut msg = MSG::default();
        while clock.message(hwnd, &mut msg, || {
            if dirty || slide.is_some() {
                None
            } else {
                ui::cover_damage(&app).map(|b| RECT {
                    left: (b.x as f32 * scale).floor() as i32,
                    top: (b.y as f32 * scale).floor() as i32,
                    right: ((b.x + b.w) as f32 * scale).ceil() as i32,
                    bottom: ((b.y + b.h) as f32 * scale).ceil() as i32,
                })
            }
        }) {
            // Back works even when the native text editor has focus.
            if msg.hwnd == input.handle
                && !input.handle.is_null()
                && ((msg.message == WM_XBUTTONUP && (msg.wParam >> 16) as u16 == XBUTTON1)
                    || (msg.message == WM_SYSKEYDOWN && msg.wParam as u16 == VK_LEFT))
            {
                PostMessageW(hwnd, GO_BACK, 0, 0);
                continue;
            }
            if !input.handle.is_null() && msg.hwnd == input.handle && msg.message == WM_KEYDOWN {
                match msg.wParam as u16 {
                    VK_ESCAPE | VK_BROWSER_BACK => app.act(Action::CancelEdit),
                    VK_RETURN => {
                        if let Some(e) = app.editor.as_mut() {
                            e.value = input.text()
                        }
                        app.act(Action::SaveEdit);
                    }
                    0x41 if GetKeyState(VK_CONTROL as i32) < 0 => {
                        input.select_all();
                        continue;
                    }
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                        continue;
                    }
                }
                if app.editor.is_none() {
                    input.close();
                    SetFocus(hwnd);
                }
                dirty = true;
                InvalidateRect(hwnd, null(), 0);
                continue;
            }
            if msg.hwnd != hwnd {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
            let lp = msg.lParam;
            let point = (
                ((lp as i16) as f32 / scale) as i32,
                (((lp >> 16) as i16) as f32 / scale) as i32,
            );
            let mut redraw = true;
            if matches!(
                msg.message,
                WM_DISPLAYCHANGE | WM_DPICHANGED | WM_EXITSIZEMOVE
            ) {
                clock.refresh(hwnd);
            }
            match msg.message {
                WM_PAINT => {
                    let mut started = Instant::now();
                    let mut moving = app.animating();
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut ps);
                    let mut rect = RECT::default();
                    GetClientRect(hwnd, &mut rect);
                    let (w, h) = (rect.right, rect.bottom);
                    if w > 0 && h > 0 && !dc.is_null() && IsIconic(hwnd) == 0 {
                        scale = (GetDpiForWindow(hwnd) as f32 / 96.)
                            .min(w as f32 / 920.)
                            .min(h as f32 / 590.);
                        if app.page == Page::Settings {
                            scale = scale.max((w as f32 / 1410.).min(h as f32 / 895.).min(1.6));
                        }
                        let next = ui::Scene::capture(&app);
                        let mut pending = None;
                        if scene != next {
                            clock.stop();
                            let interrupted = slide.take();
                            if frame.as_ref().is_some_and(|f| f.0 == w && f.1 == h) {
                                if let Some(effect) =
                                    scene.transition(next, &app, (w as f32 / scale) as i32)
                                {
                                    let old = interrupted
                                        .map(Slide::into_frame)
                                        .unwrap_or_else(|| frame.take().unwrap().3);
                                    let selection = matches!(
                                        (scene, next),
                                        (ui::Scene::List(a, _), ui::Scene::List(b, _)) if a != b
                                    );
                                    pending = Some((old, effect, selection));
                                }
                            }
                            dirty = true;
                            scene = next;
                        }
                        if !frame
                            .as_ref()
                            .is_some_and(|v| v.0 == w && v.1 == h && v.2 == scale)
                        {
                            dirty = true;
                            frame = Some((w, h, scale, Canvas::new(w, h, scale)));
                        }
                        let c = &frame.as_ref().unwrap().3;
                        let tick = moving || (slide.is_none() && clock.pending());
                        if slide
                            .as_ref()
                            .is_some_and(|s| s.finished(c) || app.cfg.reduce_motion)
                        {
                            slide = None;
                        }
                        // A slide reuses its fully drawn destination. Only live
                        // interactions (the list highlight or tilt) need new pixels.
                        if dirty
                            || (tick
                                && !ui::animate_list(&mut app, c)
                                && !ui::animate_covers(&mut app, c))
                        {
                            ui::render(&mut app, c);
                        }
                        if let Some((previous, effect, selection)) = pending {
                            slide = Some(Slide::new(previous, c, effect));
                            started = Instant::now();
                            moving = app.animating();
                            if selection {
                                app.highlight.restart();
                            }
                        }
                        dirty = false;
                        app.lift.retain(|_, motion| motion.value() > 0.);
                        app.tilt.retain(|key, _| app.lift.contains_key(key));
                        if let Some(s) = &slide {
                            s.present(c, dc);
                        } else {
                            c.present(dc);
                        }
                        if let Some(e) = &app.editor {
                            input.show(
                                hwnd,
                                &e.value,
                                editor::input(c.w, c.h),
                                scale,
                                app.cfg.theme == 6,
                            );
                        }
                    }
                    EndPaint(hwnd, &ps);
                    if moving || slide.is_some() {
                        clock.schedule(started);
                    } else {
                        clock.stop();
                    }
                    redraw = false;
                }
                WM_MOUSEMOVE | MOUSE_LEAVE => {
                    let pos = if msg.message == MOUSE_LEAVE {
                        (-1, -1)
                    } else {
                        point
                    };
                    if app.dragging {
                        if msg.message == WM_MOUSEMOVE {
                            app.drag_scale(point.0);
                        }
                    } else {
                        let before = app.hover;
                        redraw = app.pointer(pos);
                        // Moving straight between covers only changes the cards.
                        // Keep large grids out of the full repaint path.
                        let card =
                            |a| matches!(a, Action::Select(_) | Action::Play(_) | Action::None);
                        if redraw
                            && !app.cfg.reduce_motion
                            && card(before)
                            && card(app.hover)
                            && matches!(scene, ui::Scene::Grid)
                            && app.animating()
                        {
                            redraw = false;
                        }
                    }
                    if msg.message == WM_MOUSEMOVE {
                        let mut event = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut event);
                        SetCursor(LoadCursorW(
                            null_mut(),
                            if app.hover == Action::None {
                                IDC_ARROW
                            } else {
                                IDC_HAND
                            },
                        ));
                    }
                }
                WM_RBUTTONUP => {
                    down = Action::None;
                    app.context(point);
                }
                WM_LBUTTONDOWN => {
                    down = app.hit(point);
                    if down == Action::Scale {
                        SetCapture(hwnd);
                        app.dragging = true;
                        app.drag_scale(point.0);
                    } else {
                        redraw = false;
                    }
                }
                WM_LBUTTONUP | DRAG_ENDED if app.dragging => {
                    if msg.message == WM_LBUTTONUP {
                        app.drag_scale(point.0);
                        ReleaseCapture();
                    }
                    down = Action::None;
                    app.dragging = false;
                    app.save();
                }
                WM_LBUTTONUP => {
                    let a = app.hit(point);
                    if a == down {
                        if a == Action::SaveEdit {
                            if let Some(e) = app.editor.as_mut() {
                                e.value = input.text()
                            }
                        }
                        app.act(a)
                    }
                    down = Action::None;
                }
                WM_MOUSEWHEEL => {
                    let direction = ((msg.wParam >> 16) as i16).signum() as i32;
                    if app.page == Page::Settings
                        && matches!(app.tab, app::Tab::Folders | app::Tab::Hidden)
                    {
                        app.act(if direction > 0 {
                            Action::Prev
                        } else {
                            Action::More
                        })
                    } else if app.page == Page::Library
                        && !app.grid_focus
                        && !app.menu_open()
                        && !app.dragging
                        && !app.custom_art
                        && app.editor.is_none()
                    {
                        app.scroll = (app.scroll
                            - direction * if app.cfg.list { 112 } else { 128 })
                        .clamp(0, app.max_scroll);
                        app.pointer((-1, -1));
                    }
                }
                GO_BACK => app.go_back(),
                WM_SYSKEYDOWN if msg.wParam as u16 == VK_LEFT => app.go_back(),
                WM_KEYDOWN => {
                    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                    keyboard(&mut app, msg.wParam as u16, ctrl);
                    if !ctrl {
                        TranslateMessage(&msg);
                    }
                }
                WM_CHAR if app.typing => {
                    if let Some(ch) =
                        char::from_u32(msg.wParam as u32).filter(|ch| !ch.is_control())
                    {
                        if app.query.len() < 160 {
                            app.query.push(ch);
                            app.reorder()
                        }
                    }
                }
                WAKE => app.events(),
                WM_TIMER if msg.wParam == 2 => redraw = app.tick(),
                CLOSE => {
                    if app.can_close() {
                        DestroyWindow(hwnd);
                        break;
                    }
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    redraw = false
                }
            }
            if app.editor.is_none() && !input.handle.is_null() {
                input.close();
                SetFocus(hwnd);
            }
            if app.cfg.theme != theme {
                theme = app.cfg.theme;
                let value = (theme != 6) as i32;
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    (&value as *const i32).cast(),
                    4,
                );
            }
            if timed != app.timed() {
                timed = !timed;
                if timed {
                    SetTimer(hwnd, 2, 1000, None);
                } else {
                    KillTimer(hwnd, 2);
                }
            }
            if IsIconic(hwnd) != 0 {
                clock.stop();
                slide = None;
                frame = None;
                app.cache.reset()
            } else if redraw {
                dirty = true;
                // Coalesce pointer samples until the next paint. Clicks, Back
                // and key presses always request an immediate frame.
                if msg.message != WM_MOUSEMOVE || !clock.pending() || app.dragging {
                    InvalidateRect(hwnd, null(), 0);
                }
            } else if !clock.pending() && app.animating() && msg.message != WM_PAINT {
                // A new tilt can start without a change in the hovered game.
                InvalidateRect(hwnd, null(), 0);
            }
        }
        windows::Win32::System::Com::CoUninitialize();
    }
}
