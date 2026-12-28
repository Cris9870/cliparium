//! The main window: connects `panel` (what happens) and `paint` (how it looks) to
//! Windows. Created hidden at startup and only shown and hidden afterwards.
//!
//! `UI` is borrowed only for short pieces of work. Calls that make Windows send
//! messages back to us (moving, focusing, menus…) are made with it released.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

use super::drawers::{self, DRAWERS};
use super::format::LocalTime;
use super::panel::{self, Action, Hit, Key, MenuItem, Panel};
use super::render::{Font, Rect, Renderer, Surface, rect, rgba};
use super::thumbs::Thumbs;
use super::{colorref, control_font, instance, keys, paint, scale, settings_window, theme, tray};
use crate::classify::Drawer;
use crate::clipboard::PasteData;
use crate::hotkey::{self, Shortcut};
use crate::lang::text;
use crate::paste::{self, Outcome};
use crate::store::ImageVariant;
use crate::{App, maintenance, window};

pub const CLASS: PCWSTR =
    if cfg!(debug_assertions) { w!("ClipariumPanelDev") } else { w!("ClipariumPanel") };

pub const MSG_HISTORY_CHANGED: u32 = WM_APP + 1;
/// Another start of the program.
pub const MSG_SHOW: u32 = WM_APP + 2;
pub const MSG_OPEN_SETTINGS: u32 = WM_APP + 3;
/// The installer closes the app with this message (installer/cliparium.nsi).
pub const MSG_QUIT: u32 = WM_APP + 4;
pub const MSG_TRAY: u32 = WM_APP + 5;
const MSG_THUMB_READY: u32 = WM_APP + 6;
const MSG_HIDE_TO_PASTE: u32 = WM_APP + 7;
/// `wparam`: 0 pasted, 1 only copied, 2 failed.
const MSG_PASTE_DONE: u32 = WM_APP + 8;

/// A key taken by `keys`.
pub const MSG_KEY: u32 = WM_APP + 9;
pub const MSG_KEYS_RELEASED: u32 = WM_APP + 10;

const TIMER_TOAST: usize = 1;
const TIMER_REFRESH: usize = 2;
const TIMER_SCROLL: usize = 3;
/// While floating: closes the window if the user moves to another one.
const TIMER_WATCH: usize = 4;

const EDIT_ID: i32 = 100;
/// `WHEEL_PAGESCROLL` of the Windows headers: the wheel moves whole pages.
const WHEEL_WHOLE_PAGES: u32 = u32::MAX;
/// `MK_LBUTTON` of the Windows headers.
const LEFT_BUTTON_DOWN: usize = 1;

struct Ui {
    app: Arc<App>,
    panel: Panel,
    renderer: Renderer,
    surface: Surface,
    thumbs: Thumbs,
    dpi: u32,
    /// The surface does not show the current state yet.
    dirty: bool,
    /// The window that was active before ours opened; pasting goes back to it.
    previous: Option<HWND>,
    pasting: bool,
    shortcut: Option<Shortcut>,
    /// `RegisterHotKey` id in use; it alternates so a new shortcut is taken before the old one is let go.
    shortcut_id: i32,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static EDIT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static EDIT_PROC: Cell<WNDPROC> = const { Cell::new(None) };
    static EDIT_FONT: Cell<HFONT> = const { Cell::new(HFONT(std::ptr::null_mut())) };
    static EDIT_BACK: Cell<(COLORREF, HBRUSH)> = const { Cell::new((COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
    static EDIT_INK: Cell<COLORREF> = const { Cell::new(COLORREF(0)) };
    static TOOLTIPS: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// Open without the focus, which stays in the program where the paste will go.
    static FLOATING: Cell<bool> = const { Cell::new(false) };
    /// Point of the header held to move the window, in logical pixels.
    static MOVING: Cell<Option<(f64, f64)>> = const { Cell::new(None) };
    /// Where the mouse was when the window opened or a key was pressed. Until it moves away
    /// from there, it does not select: it may just be lying under the window.
    static RESTING: Cell<Option<POINT>> = const { Cell::new(None) };
    static MENU_OPEN: Cell<bool> = const { Cell::new(false) };
    /// When the window last closed because it lost the focus.
    static BLUR_HIDDEN_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok()?.as_mut().map(f))
}

fn main() -> HWND {
    WINDOW.get()
}

pub fn post(message: u32, wparam: usize, lparam: isize) {
    let _ = unsafe { PostMessageW(Some(main()), message, WPARAM(wparam), LPARAM(lparam)) };
}

// ---------------------------------------------------------------- creation

pub fn create(app: Arc<App>) -> Result<()> {
    super::load_control_fonts();
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(instance()), super::ICON_ID)?,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Cliparium"),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            panel::WIDTH as i32,
            panel::HEIGHT as i32,
            None,
            None,
            Some(instance()),
            None,
        )?;
        WINDOW.set(hwnd);
        // Rounded corners and the shadow of Windows 11.
        let corners = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corners).cast(),
            size_of_val(&corners) as u32,
        );

        let edit = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_AUTOHSCROLL | ES_NOHIDESEL) as u32),
            -10,
            -10,
            1,
            1,
            Some(hwnd),
            Some(HMENU(EDIT_ID as isize as *mut c_void)),
            Some(instance()),
            None,
        )?;
        EDIT.set(edit);
        let original = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize);
        EDIT_PROC.set(std::mem::transmute::<isize, WNDPROC>(original));

        let thumb_ready = {
            let app = app.clone();
            move || app.post(MSG_THUMB_READY)
        };
        let ui = Ui {
            panel: Panel::new(app.store.clone()),
            renderer: Renderer::new(false)?,
            surface: Surface::new(1, 1)?,
            thumbs: Thumbs::new(app.store.clone(), thumb_ready),
            dpi: 0,
            dirty: true,
            previous: None,
            pasting: false,
            shortcut: None,
            shortcut_id: 1,
            app: app.clone(),
        };
        UI.set(Some(ui));
        app.window.store(hwnd.0 as isize, Ordering::Relaxed);
        create_tooltips(hwnd);
        set_dpi(GetDpiForWindow(hwnd));
        with(|ui| ui.reset());
        apply_theme();
        Ok(())
    }
}

/// Draws with the theme of the settings from now on.
pub fn apply_theme() {
    let Some(theme) = with(|ui| {
        ui.panel.theme = theme::resolve(&ui.app.settings().theme);
        ui.dirty = true;
        ui.panel.theme
    }) else {
        return;
    };
    let border = theme.border.map_or(COLORREF(DWMWA_COLOR_DEFAULT), colorref);
    unsafe {
        let _ = DwmSetWindowAttribute(
            main(),
            DWMWA_BORDER_COLOR,
            (&raw const border).cast(),
            size_of_val(&border) as u32,
        );
    }
    sync_search_box();
    redraw();
}

fn set_dpi(dpi: u32) {
    if with(|ui| std::mem::replace(&mut ui.dpi, dpi) == dpi) != Some(false) {
        return;
    }
    let surface = Surface::new(scale(panel::WIDTH as f32, dpi), scale(panel::HEIGHT as f32, dpi));
    with(|ui| {
        if let Ok(surface) = surface {
            ui.surface = surface;
        }
        ui.dirty = true;
    });
    let font = control_font(17.0, true, dpi);
    let old = EDIT_FONT.replace(font);
    unsafe {
        SendMessageW(EDIT.get(), WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        SendMessageW(EDIT.get(), EM_SETMARGINS, Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)), Some(LPARAM(0)));
        if !old.is_invalid() {
            let _ = DeleteObject(old.into());
        }
    }
    place_tooltips(dpi);
}

impl Ui {
    fn reset(&mut self) {
        self.panel.reset();
        self.dirty = true;
        self.render();
    }

    /// Draws the current state on the surface; `WM_PAINT` copies it to the screen.
    fn render(&mut self) {
        self.dirty = false;
        self.panel.fetch_visible();
        self.thumbs.request(self.panel.visible_images());
        let now = LocalTime::from_ms(crate::clipboard::now_ms());
        let area = (0, 0, self.surface.width, self.surface.height);
        let _ = self.renderer.draw(self.surface.dc, area, self.dpi, |r| {
            paint::paint(r, &self.panel, now, &|id| self.thumbs.get(id));
        });
    }

    /// Real pixels to the logical pixels of the panel.
    fn logical(&self, lparam: LPARAM) -> (f64, f64) {
        let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
        let factor = 96.0 / self.dpi as f64;
        (x as f64 * factor, y as f64 * factor)
    }
}

// ---------------------------------------------------------------- showing and hiding

/// The shortcut opens the window, or closes it if it is already open.
fn toggle() {
    if VISIBLE.get() { hide(true) } else { show() }
}

/// Clicking the tray icon while the window is open first takes the focus away
/// (which closes it); that click must not open it again.
pub fn toggle_from_tray() {
    if BLUR_HIDDEN_AT.get().is_none_or(|at| at.elapsed() > Duration::from_millis(400)) {
        toggle();
    }
}

pub fn show() {
    if VISIBLE.get() {
        window::bring_to_front(main());
        return;
    }
    // Must be read before our window takes the focus.
    let previous = window::paste_target();
    if let Some(area) = window::place(previous, panel::WIDTH, panel::HEIGHT) {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        unsafe {
            // Arriving on a monitor with another scale sends WM_DPICHANGED.
            let _ = SetWindowPos(
                main(),
                Some(HWND_TOPMOST),
                area.left,
                area.top,
                width,
                height,
                SWP_NOACTIVATE,
            );
        }
    }
    set_dpi(unsafe { GetDpiForWindow(main()) });
    with(|ui| {
        ui.previous = previous;
        // Read again even if nothing was copied: «Hoy» may have become «Ayer».
        ui.reset();
    });
    sync_search_box();
    FLOATING.set(previous.is_some_and(can_float));
    bring_up();
}

/// Whether the window can open leaving the focus where it is. Not over programs that
/// hide their keyboard from us, nor over games, which keep the mouse for themselves.
fn can_float(previous: HWND) -> bool {
    !window::is_full_screen(previous) && !paste::blocks_input(previous)
}

/// Puts the window on screen, where it is, ready to type.
fn bring_up() {
    let (previous, shortcut) = with(|ui| (ui.previous, ui.shortcut)).unwrap_or_default();
    let floating = FLOATING.get()
        && previous == Some(unsafe { GetForegroundWindow() })
        && keys::start(shortcut);
    FLOATING.set(floating);
    VISIBLE.set(true);
    rest_mouse();
    unsafe {
        let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if floating { WS_EX_NOACTIVATE } else { WINDOW_EX_STYLE(0) };
        SetWindowLongPtrW(main(), GWL_EXSTYLE, style.0 as isize);
        let _ = ShowWindow(main(), if floating { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let _ = UpdateWindow(main());
        if floating {
            if let Some(previous) = previous {
                use_layout_of(previous);
            }
            watch_mouse(true);
            SetTimer(Some(main()), TIMER_WATCH, 100, None);
        } else {
            window::bring_to_front(main());
            // Never while floating: it would activate our window.
            let _ = SetFocus(Some(EDIT.get()));
        }
    }
}

/// Types with the keyboard layout of the program being used.
fn use_layout_of(window: HWND) {
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, None));
        if !layout.is_invalid() && layout != GetKeyboardLayout(0) {
            let _ = ActivateKeyboardLayout(layout, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0));
        }
    }
}

/// Clicks outside a window without the focus are only known by asking for them.
fn watch_mouse(on: bool) {
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { main() } else { HWND::default() },
    };
    let _ = unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) };
}

fn is_button_press(lparam: LPARAM) -> bool {
    const PRESSES: u32 = RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN;
    let mut input = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    unsafe {
        let read = GetRawInputData(
            HRAWINPUT(lparam.0 as *mut c_void),
            RID_INPUT,
            Some((&raw mut input).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        read != u32::MAX
            && input.header.dwType == RIM_TYPEMOUSE.0
            && input.data.mouse.Anonymous.Anonymous.usButtonFlags as u32 & PRESSES != 0
    }
}

/// A key pressed while floating goes to the search box as if it had the real focus.
fn on_taken_key(wparam: WPARAM, lparam: LPARAM) {
    let (key, modifiers) = keys::unpack(wparam);
    if MENU_OPEN.get() {
        return post(WM_KEYDOWN, key.0 as usize, lparam.0);
    }
    if !VISIBLE.get() || !FLOATING.get() {
        return;
    }
    if modifiers.alt && !modifiers.ctrl {
        if key == VK_F4 {
            hide(true);
        }
        return;
    }
    let edit = EDIT.get();
    if key == VK_PACKET {
        // A character sent by another program, not a key.
        let _ = unsafe { PostMessageW(Some(edit), WM_CHAR, WPARAM(lparam.0 as usize >> 16 & 0xffff), LPARAM(1)) };
        return;
    }
    let message =
        MSG { hwnd: edit, message: WM_KEYDOWN, wParam: WPARAM(key.0 as usize), lParam: lparam, ..Default::default() };
    keys::set_state(modifiers);
    unsafe {
        let _ = TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    keys::set_state(keys::Modifiers { caps: modifiers.caps, ..Default::default() });
}

/// `restore_focus` gives the focus back to the previous window (Esc, the shortcut).
/// Losing the focus to another window does not.
fn hide(restore_focus: bool) {
    // Hiding deactivates the window, which asks to hide it again.
    if !VISIBLE.replace(false) {
        return;
    }
    MOVING.set(None);
    let floating = FLOATING.get();
    if floating {
        keys::stop();
        watch_mouse(false);
    }
    if MENU_OPEN.get() {
        let _ = unsafe { EndMenu() };
    }
    if !restore_focus {
        BLUR_HIDDEN_AT.set(Some(Instant::now()));
    }
    unsafe {
        let _ = KillTimer(Some(main()), TIMER_TOAST);
        let _ = KillTimer(Some(main()), TIMER_SCROLL);
        let _ = KillTimer(Some(main()), TIMER_WATCH);
        let _ = ShowWindow(main(), SW_HIDE);
    }
    if restore_focus
        && !floating
        && let Some(previous) = with(|ui| ui.previous).flatten()
        && unsafe { IsWindow(Some(previous)) }.as_bool()
    {
        window::bring_to_front(previous);
    }
    if with(|ui| ui.pasting) != Some(true) {
        with(|ui| ui.reset());
        sync_search_box();
    }
}

pub fn quit() {
    tray::remove(main());
    unsafe { PostQuitMessage(0) };
}

/// Before the program ends: Direct2D cannot be released once Windows is closing the process.
pub fn destroy() {
    let ui = UI.take();
    let _ = unsafe { DestroyWindow(main()) };
    drop(ui);
}

/// The held point of the header stays under the mouse. Done by hand because the way
/// Windows moves a window would activate ours and take the focus from the other program.
fn move_window() {
    let (Some((x, y)), Some(dpi)) = (MOVING.get(), with(|ui| ui.dpi)) else { return };
    let mut mouse = POINT::default();
    let mut now = RECT::default();
    unsafe {
        if GetCursorPos(&mut mouse).is_err() || GetWindowRect(main(), &mut now).is_err() {
            return;
        }
        let left = mouse.x - scale(x as f32, dpi);
        let top = mouse.y - scale(y as f32, dpi);
        if (left, top) != (now.left, now.top) {
            let _ = SetWindowPos(main(), None, left, top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

// ---------------------------------------------------------------- item under the mouse

fn mouse() -> Option<POINT> {
    let mut mouse = POINT::default();
    unsafe { GetCursorPos(&mut mouse) }.is_ok().then_some(mouse)
}

fn rest_mouse() {
    RESTING.set(mouse());
}

/// Selects the item under the mouse, given in screen pixels.
fn hover(mut mouse: POINT) {
    if MENU_OPEN.get() {
        return;
    }
    let Some(dpi) = with(|ui| ui.dpi) else { return };
    if let Some(rest) = RESTING.get() {
        // Windows also says that it moved when only the window did.
        let near = scale(4.0, dpi);
        if (mouse.x - rest.x).abs() <= near && (mouse.y - rest.y).abs() <= near {
            return;
        }
        RESTING.set(None);
    }
    let _ = unsafe { ScreenToClient(main(), &mut mouse) };
    let factor = 96.0 / dpi as f64;
    let changed = with(|ui| {
        let changed = ui.panel.hover(mouse.x as f64 * factor, mouse.y as f64 * factor);
        ui.dirty |= changed;
        changed
    });
    if changed == Some(true) {
        redraw();
    }
}

/// The list moved: another item may be under the mouse.
fn hover_again() {
    if let Some(mouse) = mouse() {
        hover(mouse);
    }
}

// ---------------------------------------------------------------- shortcut

pub fn has_shortcut() -> bool {
    with(|ui| ui.shortcut.is_some()).unwrap_or(false)
}

/// Takes the new shortcut before letting go of the old one, so a shortcut used by
/// another program leaves the current one working.
pub fn change_shortcut(shortcut: Shortcut) -> bool {
    let Some((old, id)) = with(|ui| (ui.shortcut, 3 - ui.shortcut_id)) else { return false };
    if !shortcut.register(main(), id) {
        return false;
    }
    if old.is_some() {
        hotkey::unregister(main(), 3 - id);
    }
    with(|ui| {
        ui.shortcut = Some(shortcut);
        ui.shortcut_id = id;
    });
    true
}

// ---------------------------------------------------------------- events

/// Runs `f` on the panel, then whatever it asks for, and draws the result.
fn event(f: impl FnOnce(&mut Panel) -> Vec<Action>) {
    let Some(actions) = with(|ui| {
        ui.dirty = true;
        f(&mut ui.panel)
    }) else {
        return;
    };
    for action in actions {
        match action {
            Action::Paste(id) => start_paste(id),
            Action::Hide => hide(true),
            Action::ClearSearchBox => {
                let _ = unsafe { SetWindowTextW(EDIT.get(), w!("")) };
            }
            Action::ToastTimer(ms) => unsafe {
                SetTimer(Some(main()), TIMER_TOAST, ms, None);
            },
            Action::PurgeLater => {
                if let Some(store) = with(|ui| ui.app.store.clone()) {
                    maintenance::purge_later(store);
                }
            }
        }
    }
    sync_search_box();
    redraw();
}

fn redraw() {
    let _ = unsafe { InvalidateRect(Some(main()), None, false) };
}

/// Pastes an item into the previous window (Enter or click). The work happens in its
/// own thread because it waits for the keys to be released.
fn start_paste(id: i64) {
    let Some(Some((app, target))) = with(|ui| {
        (!std::mem::replace(&mut ui.pasting, true)).then(|| (ui.app.clone(), ui.previous.map(|h| h.0 as isize)))
    }) else {
        return;
    };
    let spawned = thread::Builder::new().name("paste".into()).spawn(move || {
        let own = app.window();
        let content = || {
            let store = app.store();
            match store.content(id).ok()?? {
                (Drawer::Images, file) => {
                    Some(PasteData::Image(store.read_image(&file, ImageVariant::Full).ok()?.to_vec()))
                }
                (_, text) => Some(PasteData::Text(text)),
            }
        };
        let target = target.map(|t| HWND(t as *mut c_void));
        let hide_own = || unsafe {
            SendMessageW(own, MSG_HIDE_TO_PASTE, None, None);
        };
        let result = match content().map(|data| paste::paste(own, target, &data, hide_own)) {
            Some(Ok(Outcome::Pasted)) => 0,
            Some(Ok(Outcome::CopiedOnly)) => 1,
            _ => 2,
        };
        let _ = unsafe { PostMessageW(Some(own), MSG_PASTE_DONE, WPARAM(result), LPARAM(0)) };
    });
    if spawned.is_err() {
        with(|ui| ui.pasting = false);
    }
}

fn paste_done(result: usize) {
    with(|ui| ui.pasting = false);
    if result == 0 {
        // Hidden while pasting: get ready for the next opening.
        if !VISIBLE.get() {
            with(|ui| ui.reset());
            sync_search_box();
        }
        return;
    }
    event(|p| if result == 1 { p.copied_only() } else { p.failed(text().copy_failed) });
    // Back on screen so the user sees the message.
    if !VISIBLE.get() {
        bring_up();
    }
}

fn on_key(key: VIRTUAL_KEY) -> bool {
    rest_mouse();
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    if key == VK_APPS || (key == VK_F10 && down(VK_SHIFT)) {
        menu_for_selection();
        return true;
    }
    let key = match key {
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_RETURN => Key::Enter,
        VK_DELETE => Key::Delete,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab { back: down(VK_SHIFT) },
        VK_Z if down(VK_CONTROL) => Key::Undo,
        // AltGr is Ctrl+Alt.
        VK_D if down(VK_CONTROL) && !down(VK_MENU) => Key::Favorite,
        // The picker covers the list: typing waits too.
        _ => return with(|ui| ui.panel.months.is_some()).unwrap_or(false),
    };
    let mut handled = false;
    event(|p| {
        let actions = p.key(key);
        handled = actions.is_some();
        actions.unwrap_or_default()
    });
    handled
}

fn on_wheel(wparam: WPARAM) {
    let notches = (wparam.0 >> 16) as i16 as f64 / WHEEL_DELTA as f64;
    let mut lines = 3u32;
    let mut animations = windows::core::BOOL(1);
    unsafe {
        let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some((&raw mut lines).cast()), none);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut animations).cast()), none);
    }
    let per_notch = if lines == WHEEL_WHOLE_PAGES { panel::LIST_HEIGHT * 0.9 } else { lines as f64 * 33.0 };
    // Touchpads send many small movements that are already smooth.
    let smooth = notches.abs() >= 1.0 && animations.as_bool();
    let moving = with(|ui| {
        ui.dirty = true;
        ui.panel.wheel(-notches * per_notch, smooth)
    });
    if moving == Some(true) {
        unsafe { SetTimer(Some(main()), TIMER_SCROLL, 10, None) };
    }
    RESTING.set(None);
    hover_again();
    redraw();
}

fn on_timer(id: usize) {
    let stop = |id| unsafe {
        let _ = KillTimer(Some(main()), id);
    };
    match id {
        TIMER_TOAST => {
            stop(id);
            event(Panel::toast_expired);
        }
        TIMER_WATCH => {
            if with(|ui| ui.previous).flatten() != Some(unsafe { GetForegroundWindow() }) {
                hide(false);
            }
        }
        TIMER_REFRESH => {
            stop(id);
            if VISIBLE.get() {
                event(|p| {
                    p.refresh();
                    Vec::new()
                });
            } else if with(|ui| ui.pasting) != Some(true) {
                with(|ui| ui.reset());
            }
        }
        TIMER_SCROLL => {
            let moving = with(|ui| {
                ui.dirty = true;
                ui.panel.scroll_step()
            });
            if moving != Some(true) {
                stop(id);
            }
            hover_again();
            redraw();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- right-click menu

fn menu_for_selection() {
    let found = with(|ui| {
        let item = ui.panel.menu_item()?;
        let at = ui.panel.geometry.item(ui.panel.selected);
        let y = panel::HEADER_HEIGHT + (at.top + at.height / 2.0 - ui.panel.scroll).clamp(0.0, panel::LIST_HEIGHT);
        let (x, y) = (scale(120.0, ui.dpi), scale(y as f32, ui.dpi));
        Some((item, POINT { x, y }))
    });
    if let Some(Some((item, mut point))) = found {
        let _ = unsafe { ClientToScreen(main(), &mut point) };
        item_menu(item, point);
    }
}

/// «Añadir a Favoritos», «Mover a…» a drawer, and «Borrar». Images stay images, and texts never become images.
fn item_menu(MenuItem { id, drawer, favorite, in_favorites }: MenuItem, at: POINT) {
    const DELETE: usize = 50;
    const FAVORITE: usize = 51;
    redraw();
    let dpi = with(|ui| ui.dpi).unwrap_or(96);
    let renderer = Renderer::new(true).ok();
    let mut icons = Vec::new();
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let toggle = match (favorite, in_favorites) {
            (false, _) => text().menu_add_favorite,
            (true, false) => text().menu_remove_favorite,
            (true, true) => text().menu_remove_favorite_here,
        };
        let _ = AppendMenuW(menu, MF_STRING, FAVORITE, &HSTRING::from(toggle));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        if drawer != Drawer::Images {
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(text().menu_move_to));
            for (i, info) in DRAWERS.iter().enumerate() {
                if info.id.is_none() || info.id == Some(Drawer::Images) || info.id == Some(drawer) {
                    continue;
                }
                let _ = AppendMenuW(menu, MF_STRING, i, &HSTRING::from(drawers::name(i)));
                if let Some(icon) = renderer.as_ref().and_then(|r| menu_icon(r, i, dpi)) {
                    let info =
                        MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_BITMAP, hbmpItem: icon, ..Default::default() };
                    let _ = SetMenuItemInfoW(menu, i as u32, false, &info);
                    icons.push(icon);
                }
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        let delete = if in_favorites { text().menu_delete_here } else { text().menu_delete };
        let _ = AppendMenuW(menu, MF_STRING, DELETE, &HSTRING::from(delete));
        MENU_OPEN.set(true);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, main(), None);
        MENU_OPEN.set(false);
        let _ = DestroyMenu(menu);
        for icon in icons {
            let _ = DeleteObject(icon.into());
        }
        chosen.0 as usize
    };
    match chosen {
        0 => {}
        DELETE => event(|p| p.delete(id)),
        FAVORITE => event(|p| p.toggle_favorite(id)),
        i => event(|p| {
            if let Some(drawer) = DRAWERS.get(i).and_then(|d| d.id) {
                p.move_to(id, drawer);
            }
            Vec::new()
        }),
    }
}

/// The colour of the drawer with its icon.
fn menu_icon(renderer: &Renderer, index: usize, dpi: u32) -> Option<HBITMAP> {
    let size = scale(20.0, dpi);
    let surface = Surface::new(size, size).ok()?;
    let drawer = &DRAWERS[index];
    let colors = with(|ui| &ui.panel.theme.drawers[index])?;
    renderer
        .draw(surface.dc, (0, 0, size, size), dpi, |r| {
            r.clear(None);
            r.fill_rounded(rect(0.0, 0.0, 20.0, 20.0), 5.0, rgba(colors.tab, 1.0));
            r.icon(drawer.icon, 3.0, 3.0, 14.0, rgba(colors.icon, 1.0));
        })
        .ok()?;
    Some(surface.into_bitmap())
}

// ---------------------------------------------------------------- search box

/// The search box always has the keyboard focus. While not searching it waits outside
/// the visible area, so the first letter typed (dead keys and IME included) lands in it.
fn sync_search_box() {
    let Some((open, dpi, area, colors)) = with(|ui| {
        let results = ui.renderer.text_width(&paint::result_count(&ui.panel), Font::Range);
        (ui.panel.search_open, ui.dpi, paint::search_text_area(results), &ui.panel.theme.drawers[ui.panel.current])
    }) else {
        return;
    };
    let edit = EDIT.get();
    let color = colorref(colors.back);
    let old_ink = EDIT_INK.replace(colorref(colors.ink));
    let repaint =
        EDIT_BACK.get().0 != color || EDIT_BACK.get().1.is_invalid() || old_ink != colorref(colors.ink);
    if repaint {
        let (_, old) = EDIT_BACK.replace((color, unsafe { CreateSolidBrush(color) }));
        let _ = unsafe { DeleteObject(old.into()) };
    }
    if !open && unsafe { GetWindowTextLengthW(edit) } > 0 {
        let _ = unsafe { SetWindowTextW(edit, w!("")) };
    }
    let height = 22.0;
    let area: Rect = if open {
        rect(area.x, (area.h - height) / 2.0, area.w, height)
    } else {
        rect(-1000.0, -1000.0, area.w, height)
    };
    unsafe {
        let _ = SetWindowPos(
            edit,
            None,
            scale(area.x, dpi),
            scale(area.y, dpi),
            scale(area.w, dpi),
            scale(area.h, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if repaint {
            let _ = InvalidateRect(Some(edit), None, true);
        }
    }
}

fn edit_text() -> String {
    let edit = EDIT.get();
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
        let len = GetWindowTextW(edit, &mut buffer) as usize;
        String::from_utf16_lossy(&buffer[..len])
    }
}

/// «Buscar en textos», softer than what is typed.
fn paint_placeholder(edit: HWND) {
    let Some((text, dpi)) = with(|ui| (paint::placeholder(&ui.panel), ui.dpi)) else { return };
    let back = EDIT_BACK.get().0.0;
    let ink = EDIT_INK.get().0;
    let mix = |shift: u32| (((back >> shift & 0xff) * 3 + (ink >> shift & 0xff) * 7) / 10) << shift;
    let mut text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let _ = HideCaret(Some(edit));
        let dc = GetDC(Some(edit));
        let old = SelectObject(dc, EDIT_FONT.get().into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(mix(0) | mix(8) | mix(16)));
        let mut area = RECT::default();
        let _ = GetClientRect(edit, &mut area);
        // Leaves the text cursor visible at the start.
        area.left += scale(1.0, dpi);
        DrawTextW(dc, &mut text, &mut area, DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        ReleaseDC(Some(edit), dc);
        let _ = ShowCaret(Some(edit));
    }
}

/// Without the focus, Windows does not show the text cursor of the search box.
fn paint_caret(edit: HWND) {
    let Some(dpi) = with(|ui| ui.dpi) else { return };
    let text: Vec<u16> = edit_text().encode_utf16().collect();
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        let (from, to) = (WPARAM((&raw mut start) as usize), LPARAM((&raw mut end) as isize));
        SendMessageW(edit, EM_GETSEL, Some(from), Some(to));
        if start != end {
            return;
        }
        let dc = GetDC(Some(edit));
        let old = SelectObject(dc, EDIT_FONT.get().into());
        // The box only gives the place of existing characters: after the last one, add its width.
        let place = |i: usize| SendMessageW(edit, EM_POSFROMCHAR, Some(WPARAM(i)), None).0 as i16 as i32;
        let end = (end as usize).min(text.len());
        let x = if text.is_empty() {
            0
        } else if end < text.len() {
            place(end)
        } else {
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(dc, &text[end - 1..], &mut size);
            place(end - 1) + size.cx
        };
        let mut area = RECT::default();
        let _ = GetClientRect(edit, &mut area);
        let width = scale(1.0, dpi).max(1);
        area.left = x.min(area.right - width);
        area.right = area.left + width;
        let ink = CreateSolidBrush(EDIT_INK.get());
        FillRect(dc, &area, ink);
        let _ = DeleteObject(ink.into());
        SelectObject(dc, old);
        ReleaseDC(Some(edit), dc);
    }
}

/// Ctrl+Backspace: the native box would type a strange character instead.
fn delete_previous_word(edit: HWND) {
    let text: Vec<u16> = edit_text().encode_utf16().collect();
    let (mut start, mut end) = (0u32, 0u32);
    unsafe {
        SendMessageW(
            edit,
            EM_GETSEL,
            Some(WPARAM((&raw mut start) as usize)),
            Some(LPARAM((&raw mut end) as isize)),
        );
        if start == end {
            let space = |i: usize| text[i] == b' ' as u16;
            let mut i = (start as usize).min(text.len());
            while i > 0 && space(i - 1) {
                i -= 1;
            }
            while i > 0 && !space(i - 1) {
                i -= 1;
            }
            SendMessageW(edit, EM_SETSEL, Some(WPARAM(i)), Some(LPARAM(end as isize)));
        }
        let empty = [0u16];
        SendMessageW(edit, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(empty.as_ptr() as isize)));
    }
}

unsafe extern "system" fn edit_proc(edit: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if FLOATING.get() {
        match msg {
            // The box would take the focus when clicked: only move its cursor.
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let at = unsafe { SendMessageW(edit, EM_CHARFROMPOS, None, Some(lparam)) }.0 & 0xffff;
                let (from, to) = if msg == WM_LBUTTONDOWN { (at, at) } else { (0, -1) };
                unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(from as usize)), Some(LPARAM(to))) };
                let _ = unsafe { InvalidateRect(Some(edit), None, true) };
                return LRESULT(0);
            }
            // The box draws on its own after a key: draw all of it again, with our cursor.
            WM_KEYDOWN | WM_CHAR => {
                let _ = unsafe { InvalidateRect(Some(edit), None, true) };
            }
            _ => {}
        }
    }
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN if msg == WM_KEYDOWN || wparam.0 == VK_F10.0 as usize => {
            let key = VIRTUAL_KEY(wparam.0 as u16);
            if on_key(key) {
                // The character of a key that was ours (Ctrl+Z) is already waiting.
                let mut message = MSG::default();
                let _ = unsafe { PeekMessageW(&mut message, Some(edit), WM_CHAR, WM_CHAR, PM_REMOVE) };
                return LRESULT(0);
            }
        }
        WM_CHAR => {
            // Keys that are ours would beep or be typed.
            if matches!(wparam.0, 0x09 | 0x0a | 0x0d | 0x1b) {
                return LRESULT(0);
            }
            if wparam.0 == 0x7f {
                delete_previous_word(edit);
                return LRESULT(0);
            }
        }
        // Where the wheel goes depends on a Windows setting; it is always for the list.
        WM_MOUSEWHEEL => return unsafe { SendMessageW(main(), msg, Some(wparam), Some(lparam)) },
        WM_PAINT => {
            let result = unsafe { CallWindowProcW(EDIT_PROC.get(), edit, msg, wparam, lparam) };
            if unsafe { GetWindowTextLengthW(edit) } == 0 {
                paint_placeholder(edit);
            }
            if FLOATING.get() {
                paint_caret(edit);
            }
            return result;
        }
        _ => {}
    }
    unsafe { CallWindowProcW(EDIT_PROC.get(), edit, msg, wparam, lparam) }
}

// ---------------------------------------------------------------- names under the mouse

fn tooltip_areas() -> Vec<Rect> {
    let height = panel::HEIGHT as f32 / DRAWERS.len() as f32;
    let mut areas: Vec<Rect> =
        (0..DRAWERS.len()).map(|i| rect(0.0, i as f32 * height, panel::RAIL_WIDTH as f32, height)).collect();
    areas.push(rect(panel::WIDTH as f32 - 46.0, 0.0, 46.0, panel::HEADER_HEIGHT as f32));
    areas
}

fn tool(index: usize, area: Rect, dpi: u32) -> TTTOOLINFOW {
    TTTOOLINFOW {
        cbSize: size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_SUBCLASS,
        hwnd: main(),
        uId: index,
        rect: RECT {
            left: scale(area.x, dpi),
            top: scale(area.y, dpi),
            right: scale(area.x + area.w, dpi),
            bottom: scale(area.y + area.h, dpi),
        },
        // Asks for the text with TTN_GETDISPINFOW.
        lpszText: PWSTR(-1isize as *mut u16),
        ..Default::default()
    }
}

fn create_tooltips(owner: HWND) {
    let created = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASSW,
            None,
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            Some(instance()),
            None,
        )
    };
    let Ok(tooltips) = created else { return };
    TOOLTIPS.set(tooltips);
    for (i, area) in tooltip_areas().into_iter().enumerate() {
        let tool = tool(i, area, 96);
        unsafe { SendMessageW(tooltips, TTM_ADDTOOLW, None, Some(LPARAM((&raw const tool) as isize))) };
    }
}

fn place_tooltips(dpi: u32) {
    for (i, area) in tooltip_areas().into_iter().enumerate() {
        let tool = tool(i, area, dpi);
        unsafe { SendMessageW(TOOLTIPS.get(), TTM_NEWTOOLRECTW, None, Some(LPARAM((&raw const tool) as isize))) };
    }
}

fn tooltip_text(lparam: LPARAM) {
    let header = unsafe { &*(lparam.0 as *const NMHDR) };
    if header.code != TTN_GETDISPINFOW {
        return;
    }
    let name = match DRAWERS.get(header.idFrom) {
        Some(_) => drawers::name(header.idFrom),
        None if with(|ui| ui.panel.search_open) == Some(true) => text().close_search,
        None => text().search,
    };
    let info = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
    for (to, from) in info.szText.iter_mut().zip(name.encode_utf16().chain([0])) {
        *to = from;
    }
}

// ---------------------------------------------------------------- messages

fn on_paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        with(|ui| {
            if ui.dirty {
                ui.render();
            }
            let (w, h) = (ui.surface.width, ui.surface.height);
            let _ = BitBlt(dc, 0, 0, w, h, Some(ui.surface.dc), 0, 0, SRCCOPY);
        });
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let logical = || with(|ui| ui.logical(lparam)).unwrap_or((-1.0, -1.0));
    match msg {
        WM_PAINT => on_paint(hwnd),
        WM_ERASEBKGND => return LRESULT(1),
        WM_HOTKEY => {
            // While choosing a new shortcut, the current one is just another answer.
            if !settings_window::shortcut_pressed() {
                toggle();
            }
        }
        WM_MOUSEACTIVATE if FLOATING.get() => return LRESULT(MA_NOACTIVATE as isize),
        WM_INPUT => {
            if FLOATING.get() && VISIBLE.get() && is_button_press(lparam) && !window::mouse_over_own() {
                hide(false);
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        MSG_KEY => on_taken_key(wparam, lparam),
        MSG_KEYS_RELEASED => keys::remove(),
        // Clicking another window closes ours, without moving the focus back.
        WM_ACTIVATE if (wparam.0 & 0xffff) as u32 == WA_INACTIVE => hide(false),
        WM_SETFOCUS => {
            let _ = unsafe { SetFocus(Some(EDIT.get())) };
        }
        // Alt+F4 hides it; only «Salir» in the tray ends the app.
        WM_CLOSE => hide(true),
        WM_LBUTTONDOWN => {
            let (x, y) = logical();
            unsafe { SetCapture(hwnd) };
            event(|p| p.press(x, y));
            MOVING.set(with(|ui| ui.panel.moving_window()).unwrap_or(false).then_some((x, y)));
        }
        WM_MOUSEMOVE if MOVING.get().is_some() => move_window(),
        WM_MOUSEMOVE if wparam.0 & LEFT_BUTTON_DOWN != 0 => {
            let (_, y) = logical();
            if with(|ui| ui.panel.drag(y)) == Some(true) {
                event(|_| Vec::new());
            }
        }
        WM_MOUSEMOVE => {
            let mut mouse = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
            let _ = unsafe { ClientToScreen(hwnd, &mut mouse) };
            hover(mouse);
        }
        WM_LBUTTONUP => {
            let (x, y) = logical();
            MOVING.set(None);
            let _ = unsafe { ReleaseCapture() };
            event(|p| p.release(x, y));
        }
        WM_RBUTTONUP => {
            let (x, y) = logical();
            let item = with(|ui| {
                ui.dirty = true;
                ui.panel.context_item(x, y)
            });
            if let Some(Some(item)) = item {
                let mut point = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = unsafe { ClientToScreen(hwnd, &mut point) };
                item_menu(item, point);
            }
        }
        WM_SETCURSOR => {
            // Things that react to a click show it.
            let mut point = POINT::default();
            let over = unsafe {
                let _ = GetCursorPos(&mut point);
                let _ = ScreenToClient(hwnd, &mut point);
                with(|ui| {
                    let factor = 96.0 / ui.dpi as f64;
                    ui.panel.hit(point.x as f64 * factor, point.y as f64 * factor)
                })
            };
            if HWND(wparam.0 as *mut c_void) == hwnd && over == Some(Hit::Undo) {
                unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
                return LRESULT(1);
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        // Something else took the mouse, such as a system message.
        WM_CAPTURECHANGED => MOVING.set(None),
        // Light or dark mode of Windows, for the automatic theme.
        WM_SETTINGCHANGE => apply_theme(),
        WM_MOUSEWHEEL => on_wheel(wparam),
        WM_TIMER => on_timer(wparam.0),
        WM_COMMAND if (wparam.0 & 0xffff) as i32 == EDIT_ID => {
            if (wparam.0 >> 16) as u32 == EN_CHANGE {
                let text = edit_text();
                rest_mouse();
                event(|p| p.typed(&text));
            }
        }
        WM_CTLCOLOREDIT => {
            let (color, brush) = EDIT_BACK.get();
            let dc = HDC(wparam.0 as *mut c_void);
            unsafe {
                SetTextColor(dc, EDIT_INK.get());
                SetBkColor(dc, color);
            }
            return LRESULT(brush.0 as isize);
        }
        WM_NOTIFY => tooltip_text(lparam),
        WM_DPICHANGED => {
            set_dpi((wparam.0 & 0xffff) as u32);
            // While hidden, `show` decides the size and the place.
            if VISIBLE.get() {
                let r = unsafe { *(lparam.0 as *const RECT) };
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ =
                    unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags) };
                sync_search_box();
                redraw();
            }
        }
        // A burst of copies causes one reload.
        MSG_HISTORY_CHANGED => {
            unsafe { SetTimer(Some(hwnd), TIMER_REFRESH, 50, None) };
        }
        MSG_THUMB_READY => {
            let any = with(|ui| {
                let any = ui.thumbs.receive(&ui.renderer);
                ui.dirty |= any;
                any
            });
            if any == Some(true) {
                redraw();
            }
        }
        MSG_HIDE_TO_PASTE => hide(false),
        MSG_PASTE_DONE => paste_done(wparam.0),
        MSG_SHOW => show(),
        MSG_OPEN_SETTINGS => open_settings(),
        MSG_QUIT => quit(),
        MSG_TRAY => tray::on_message(hwnd, wparam, lparam),
        WM_ENDSESSION if wparam.0 != 0 => {
            if let Some(app) = app() {
                maintenance::purge_now(&app.store);
            }
        }
        _ if tray::is_taskbar_created(msg) => tray::add(hwnd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

pub fn app() -> Option<Arc<App>> {
    with(|ui| ui.app.clone())
}

pub fn open_settings() {
    if let Some(app) = app() {
        settings_window::open(&app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{self, ContentKind, NewItem};

    fn place() -> (i32, i32) {
        let mut area = RECT::default();
        unsafe { GetWindowRect(main(), &mut area) }.unwrap();
        (area.left, area.top)
    }

    /// The real window, never shown: the mouse is only read.
    #[test]
    fn the_header_moves_the_real_window_and_themes_reach_it() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::for_tests(dir.path());
        create(app.clone()).unwrap();
        let dpi = with(|ui| ui.dpi).unwrap();
        let at = |x: f32, y: f32| LPARAM((scale(y, dpi) << 16 | scale(x, dpi)) as isize);
        let send = |message: u32, buttons: usize, at: LPARAM| unsafe {
            SendMessageW(main(), message, Some(WPARAM(buttons)), Some(at));
        };
        // Where the window has to be for the held point to be under the mouse.
        let wanted = |x: f32, y: f32| {
            let mut mouse = POINT::default();
            unsafe { GetCursorPos(&mut mouse) }.unwrap();
            (mouse.x - scale(x, dpi), mouse.y - scale(y, dpi))
        };
        let near = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;

        // Again if the user moves the mouse in the middle.
        let followed = (0..50).any(|_| {
            send(WM_LBUTTONDOWN, LEFT_BUTTON_DOWN, at(120.0, 20.0));
            send(WM_MOUSEMOVE, LEFT_BUTTON_DOWN, at(120.0, 20.0));
            let done = near(place(), wanted(120.0, 20.0));
            send(WM_LBUTTONUP, 0, at(120.0, 20.0));
            done
        });
        assert!(followed);
        assert!(MOVING.get().is_none());

        let still = place();
        send(WM_MOUSEMOVE, 0, at(200.0, 30.0));
        assert_eq!(place(), still, "not held");
        send(WM_LBUTTONDOWN, LEFT_BUTTON_DOWN, at(200.0, 300.0));
        send(WM_MOUSEMOVE, LEFT_BUTTON_DOWN, at(200.0, 320.0));
        assert_eq!(place(), still, "the list is not a handle");
        send(WM_LBUTTONUP, 0, at(0.0, -50.0));

        for text in ["uno", "dos", "tres"] {
            let normalized = store::normalize(text);
            app.store()
                .save(&NewItem {
                    drawer: Drawer::Texts,
                    content: text,
                    normalized: &normalized,
                    source_exe: None,
                    source_name: None,
                    size: None,
                    hash: store::content_hash(ContentKind::Text, text.as_bytes()),
                    copied_at: crate::clipboard::now_ms(),
                })
                .unwrap();
        }
        with(|ui| ui.panel.reset());
        let selected = || with(|ui| ui.panel.selected);
        let row = |row: f32| at(150.0, panel::HEADER_HEIGHT as f32 + 32.0 + row * 40.0 + 20.0);
        // The window opens under a mouse that is not moving.
        let mut rest = POINT { x: row(1.0).0 as i16 as i32, y: (row(1.0).0 >> 16) as i16 as i32 };
        let _ = unsafe { ClientToScreen(main(), &mut rest) };
        RESTING.set(Some(rest));
        send(WM_MOUSEMOVE, 0, row(1.0));
        assert_eq!(selected(), Some(0));
        send(WM_MOUSEMOVE, 0, row(2.0));
        assert_eq!(selected(), Some(2));
        send(WM_MOUSEMOVE, 0, row(1.0));
        assert_eq!(selected(), Some(1), "once it moves, it selects anywhere");

        app.set_theme("noche").unwrap();
        assert_eq!(with(|ui| ui.panel.theme.id), Some("noche"));
        assert_eq!((EDIT_BACK.get().0, EDIT_INK.get()), (colorref(0x1d1d24), colorref(0xf1f1f6)));
        destroy();
    }
}
