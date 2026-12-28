//! «Ajustes»: native controls on cards drawn like the main window. Created when
//! asked for and destroyed when closed.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use super::drawers::{INK, Rgb, WHITE};
use super::render::{Align, Font, Rect, Renderer, Surface, rect, rgba};
use super::{ICON_ID, colorref, control_font, format, instance, paint::paint_theme_choice, scale, theme};
use crate::hotkey::Shortcut;
use crate::lang;
use crate::settings::IMAGE_LIMITS;
use crate::{App, autostart, maintenance};

const CLASS: PCWSTR = w!("ClipariumSettings");
const BACK: Rgb = 0xe9ebee;
const WIDTH: f32 = 980.0;
const HEIGHT: f32 = 556.0;
const STYLE: WINDOW_STYLE =
    WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);

// Control ids. The image limit uses LIMIT (nunca) to LIMIT + 3.
const SHORTCUT: i32 = 10;
const AUTOSTART: i32 = 11;
const LIMIT: i32 = 12;
const CLEAR: i32 = 20;
const PROGRAMS: i32 = 21;
const REMOVE: i32 = 22;
const NEW_PROGRAM: i32 = 23;
const ADD: i32 = 24;
/// One for each of `theme::choices`.
const THEME: i32 = 30;

struct State {
    app: Arc<App>,
    window: HWND,
    renderer: Renderer,
    dpi: u32,
    fonts: Vec<HFONT>,
    white: HBRUSH,
    back: HBRUSH,
    /// Waiting for the user to press a new shortcut.
    capturing: bool,
    shortcut_label: String,
    shortcut_error: String,
    disk: String,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn window() -> Option<HWND> {
    with(|s| s.window)
}

fn control(id: i32) -> HWND {
    window().and_then(|w| unsafe { GetDlgItem(Some(w), id) }.ok()).unwrap_or_default()
}

fn send(id: i32, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { SendMessageW(control(id), message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

// ---------------------------------------------------------------- layout, in logical pixels

const GAP: f32 = 12.0;
const LEFT: Rect = rect(20.0, 56.0, 380.0, 0.0);
const RIGHT: Rect = rect(412.0, 56.0, 308.0, HEIGHT - 56.0 - 20.0);

const THEMES: Rect = rect(732.0, 56.0, 228.0, HEIGHT - 56.0 - 20.0);
const THEMES_CARD: usize = 5;

/// Shortcut, start, image limit, history (left), excluded programs and theme (right).
const CARD_HEIGHTS: [f32; 4] = [110.0, 78.0, 146.0, 110.0];

fn card(index: usize) -> Rect {
    match CARD_HEIGHTS.get(index) {
        Some(&height) => {
            let above: f32 = CARD_HEIGHTS[..index].iter().map(|h| h + GAP).sum();
            rect(LEFT.x, LEFT.y + above, LEFT.w, height)
        }
        None if index == THEMES_CARD => THEMES,
        None => RIGHT,
    }
}

/// Place of each control.
fn places() -> Vec<(i32, Rect)> {
    let row = |card: Rect, y: f32, h: f32| rect(card.x + 16.0, card.y + y, card.w - 32.0, h);
    let (shortcut, start, limit, history, programs) = (card(0), card(1), card(2), card(3), card(4));
    let mut out = vec![
        (SHORTCUT, rect(shortcut.x + shortcut.w - 16.0 - 96.0, shortcut.y + 40.0, 96.0, 32.0)),
        (AUTOSTART, row(start, 38.0, 28.0)),
    ];
    for i in 0..=IMAGE_LIMITS.len() as i32 {
        let (column, line) = ((i % 2) as f32, (i / 2) as f32);
        out.push((LIMIT + i, rect(limit.x + 16.0 + column * 174.0, limit.y + 78.0 + line * 28.0, 170.0, 26.0)));
    }
    let bottom = programs.y + programs.h - 16.0;
    out.extend([
        (CLEAR, rect(history.x + 16.0, history.y + 62.0, 196.0, 32.0)),
        (PROGRAMS, rect(programs.x + 16.0, programs.y + 80.0, programs.w - 32.0, bottom - 84.0 - programs.y - 80.0)),
        (REMOVE, rect(programs.x + 16.0, bottom - 74.0, 90.0, 32.0)),
        (NEW_PROGRAM, rect(programs.x + 26.0, bottom - 26.0, programs.w - 32.0 - 20.0 - 100.0, 20.0)),
        (ADD, rect(programs.x + programs.w - 16.0 - 90.0, bottom - 32.0, 90.0, 32.0)),
    ]);
    let themes = card(THEMES_CARD);
    for i in 0..theme::choices().len() as i32 {
        out.push((THEME + i, row(themes, 82.0 + i as f32 * 55.0, 52.0)));
    }
    out
}

fn shortcut_box() -> Rect {
    let c = card(0);
    rect(c.x + 16.0, c.y + 40.0, c.w - 32.0 - 96.0 - 10.0, 32.0)
}

fn paint(r: &Renderer, state: &State) {
    let ink = rgba(INK, 1.0);
    let soft = rgba(INK, 0.7);
    r.clear(Some(BACK));
    r.text(lang::text().settings, Font::Title, rect(20.0, 16.0, 300.0, 28.0), 1, Align::Left, ink);
    let card_with = |index: usize, title: &str, help: &str| {
        let c = card(index);
        r.fill_rounded(c, 8.0, rgba(WHITE, 1.0));
        r.text(title, Font::Group, rect(c.x + 16.0, c.y + 14.0, c.w - 32.0, 18.0), 1, Align::Left, ink);
        let lines = r.lines(help, Font::Help, c.w - 32.0).min(2);
        let area = rect(c.x + 16.0, c.y + 36.0, c.w - 32.0, 18.0 * lines as f32);
        r.text(help, Font::Help, area, lines, Align::Left, soft);
        c
    };

    let c = card_with(0, lang::text().shortcut, "");
    let area = shortcut_box();
    r.fill_rounded(area, 6.0, rgba(BACK, 1.0));
    if state.capturing {
        r.stroke_rounded(area.inset(1.0), 5.0, 2.0, ink);
    }
    let (text, font) = if state.capturing {
        (lang::text().shortcut_waiting, Font::Item)
    } else {
        (state.shortcut_label.as_str(), Font::ItemBold)
    };
    r.text(text, font, rect(area.x + 10.0, area.y, area.w - 20.0, area.h), 1, Align::Left, ink);
    r.text(&state.shortcut_error, Font::Help, rect(c.x + 16.0, c.y + 80.0, c.w - 32.0, 18.0), 1, Align::Left, ink);

    card_with(1, lang::text().start, "");
    card_with(2, lang::text().limit, lang::text().limit_help);
    card_with(3, lang::text().history, &state.disk);
    card_with(4, lang::text().excluded, lang::text().excluded_help);
    card_with(THEMES_CARD, lang::text().theme, lang::text().theme_help);
    let c = card(4);
    let bottom = c.y + c.h - 16.0;
    r.fill_rounded(rect(c.x + 16.0, bottom - 32.0, c.w - 32.0 - 100.0, 32.0), 6.0, rgba(BACK, 1.0));
}

// ---------------------------------------------------------------- creation

pub fn open(app: &Arc<App>) {
    if let Some(window) = window() {
        unsafe {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        crate::window::bring_to_front(window);
        return;
    }
    let (width, height) = outer_size(unsafe { GetDpiForSystem() });
    let mut work = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut work).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    let x = work.left + (work.right - work.left - width).max(0) / 2;
    let y = work.top + (work.bottom - work.top - height).max(0) / 2;
    if let Some(window) = create(app, x, y, WINDOW_EX_STYLE(0)) {
        let _ = unsafe { ShowWindow(window, SW_SHOW) };
        crate::window::bring_to_front(window);
        let _ = unsafe { SetFocus(Some(control(SHORTCUT))) };
    }
}

/// The window with the saved settings, still hidden.
fn create(app: &Arc<App>, x: i32, y: i32, style: WINDOW_EX_STYLE) -> Option<HWND> {
    let renderer = Renderer::new(false).ok()?;
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(instance()), ICON_ID).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let (width, height) = outer_size(GetDpiForSystem());
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT | style,
            CLASS,
            &HSTRING::from(lang::text().settings_title),
            STYLE,
            x,
            y,
            width,
            height,
            None,
            None,
            Some(instance()),
            None,
        )
        .ok()?;
        STATE.set(Some(State {
            app: app.clone(),
            window,
            renderer,
            dpi: 0,
            fonts: Vec::new(),
            white: CreateSolidBrush(colorref(WHITE)),
            back: CreateSolidBrush(colorref(BACK)),
            capturing: false,
            shortcut_label: String::new(),
            shortcut_error: String::new(),
            disk: String::new(),
        }));
        create_controls(window);
        set_dpi(GetDpiForWindow(window));
        load();
        Some(window)
    }
}

pub fn destroy() {
    if let Some(window) = window() {
        let _ = unsafe { DestroyWindow(window) };
    }
}

/// Size with the title bar.
fn outer_size(dpi: u32) -> (i32, i32) {
    let mut area = RECT { left: 0, top: 0, right: scale(WIDTH, dpi), bottom: scale(HEIGHT, dpi) };
    let _ = unsafe { AdjustWindowRectExForDpi(&mut area, STYLE, false, WS_EX_CONTROLPARENT, dpi) };
    (area.right - area.left, area.bottom - area.top)
}

/// In the order of the Tab key.
fn create_controls(window: HWND) {
    let add = |id: i32, class: PCWSTR, text: &str, style: i32| unsafe {
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            &HSTRING::from(text),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32),
            0,
            0,
            0,
            0,
            Some(window),
            Some(HMENU(id as isize as *mut c_void)),
            Some(instance()),
            None,
        );
    };
    let (button, edit, list) = (w!("BUTTON"), w!("EDIT"), w!("LISTBOX"));
    let tab = WS_TABSTOP.0 as i32;
    let group = WS_GROUP.0 as i32;
    add(SHORTCUT, button, lang::text().shortcut_change, BS_OWNERDRAW | tab);
    // Windows cuts the last letter of some labels («tray») without a space after it.
    add(AUTOSTART, button, &format!("{}\u{a0}", lang::text().autostart), BS_AUTOCHECKBOX | tab);
    add(LIMIT, button, lang::text().never, BS_AUTORADIOBUTTON | tab | group);
    for (i, days) in IMAGE_LIMITS.iter().enumerate() {
        add(LIMIT + 1 + i as i32, button, &(lang::text().days)(*days), BS_AUTORADIOBUTTON);
    }
    add(CLEAR, button, lang::text().clear, BS_OWNERDRAW | tab | group);
    let list_style = LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT;
    add(PROGRAMS, list, "", list_style | tab | WS_VSCROLL.0 as i32);
    add(REMOVE, button, lang::text().remove, BS_OWNERDRAW | tab);
    add(NEW_PROGRAM, edit, "", ES_AUTOHSCROLL | tab);
    add(ADD, button, lang::text().add, BS_OWNERDRAW | tab);
    for (i, (_, name)) in theme::choices().enumerate() {
        add(THEME + i as i32, button, name, BS_OWNERDRAW | tab);
    }
}

fn set_dpi(dpi: u32) {
    let font = control_font(14.0, true, dpi);
    let Some((window, old)) = with(|s| {
        s.dpi = dpi;
        (s.window, std::mem::replace(&mut s.fonts, vec![font]))
    }) else {
        return;
    };
    for (id, area) in places() {
        send(id, WM_SETFONT, font.0 as usize, 1);
        unsafe {
            let _ = SetWindowPos(
                control(id),
                None,
                scale(area.x, dpi),
                scale(area.y, dpi),
                scale(area.w, dpi),
                scale(area.h, dpi),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    send(PROGRAMS, LB_SETITEMHEIGHT, 0, scale(28.0, dpi) as isize);
    let hint = HSTRING::from(lang::text().excluded_example);
    send(NEW_PROGRAM, EM_SETCUEBANNER, 1, hint.as_ptr() as isize);
    unsafe {
        for font in old {
            let _ = DeleteObject(font.into());
        }
        let _ = InvalidateRect(Some(window), None, true);
    }
}

// ---------------------------------------------------------------- contents

/// Shows the saved settings.
fn load() {
    let Some(app) = with(|s| s.app.clone()) else { return };
    let settings = app.settings();
    with(|s| {
        s.shortcut_label =
            Shortcut::parse(&settings.shortcut).map_or(settings.shortcut.clone(), |shortcut| shortcut.label());
    });
    send(AUTOSTART, BM_SETCHECK, autostart::is_enabled() as usize, 0);
    show_limit(settings.image_limit_days);
    show_programs(&settings.excluded_programs, None);
    show_theme(&settings.theme);
    refresh_disk();
}

fn refresh_disk() {
    let Some(app) = with(|s| s.app.clone()) else { return };
    let used = app.store().disk_usage();
    with(|s| s.disk = (lang::text().disk_used)(&format::bytes(used)));
    redraw();
}

fn redraw() {
    if let Some(window) = window() {
        let _ = unsafe { InvalidateRect(Some(window), None, false) };
    }
}

fn show_limit(days: Option<u32>) {
    let chosen = days.and_then(|d| IMAGE_LIMITS.iter().position(|&l| l == d)).map_or(0, |i| i as i32 + 1);
    for i in 0..=IMAGE_LIMITS.len() as i32 {
        send(LIMIT + i, BM_SETCHECK, (i == chosen) as usize, 0);
    }
}

fn show_theme(chosen: &str) {
    for (i, (id, name)) in theme::choices().enumerate() {
        let button = control(THEME + i as i32);
        // Not drawn, but screen readers say it.
        let text = if id == chosen { (lang::text().theme_chosen)(name) } else { name.to_string() };
        unsafe {
            let _ = SetWindowTextW(button, &HSTRING::from(text));
            let _ = InvalidateRect(Some(button), None, false);
        }
    }
}

fn show_programs(programs: &[String], select: Option<usize>) {
    send(PROGRAMS, LB_RESETCONTENT, 0, 0);
    for program in programs {
        let text = HSTRING::from(program.as_str());
        send(PROGRAMS, LB_ADDSTRING, 0, text.as_ptr() as isize);
    }
    if let Some(index) = select.filter(|_| !programs.is_empty()) {
        send(PROGRAMS, LB_SETCURSEL, index.min(programs.len() - 1), 0);
    }
    update_remove_button();
}

fn update_remove_button() {
    let selected = send(PROGRAMS, LB_GETCURSEL, 0, 0) >= 0;
    let _ = unsafe { EnableWindow(control(REMOVE), selected) };
}

fn title() -> HSTRING {
    HSTRING::from(lang::text().settings_title)
}

fn ask(text: &str) -> bool {
    let answer = unsafe {
        MessageBoxW(window(), &HSTRING::from(text), &title(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
    };
    answer == IDYES
}

fn report(result: Result<(), String>) {
    if let Err(message) = result {
        unsafe { MessageBoxW(window(), &HSTRING::from(message), &title(), MB_OK | MB_ICONWARNING) };
    }
}

// ---------------------------------------------------------------- actions

fn on_command(id: i32, code: u32) {
    let Some(app) = with(|s| s.app.clone()) else { return };
    match id {
        SHORTCUT if code == BN_CLICKED => {
            let capturing = with(|s| {
                s.shortcut_error.clear();
                s.capturing
            });
            set_capturing(capturing == Some(false));
        }
        AUTOSTART if code == BN_CLICKED => {
            let wanted = send(AUTOSTART, BM_GETCHECK, 0, 0) == 1;
            report(app.set_autostart(wanted));
            send(AUTOSTART, BM_SETCHECK, autostart::is_enabled() as usize, 0);
        }
        _ if code == BN_CLICKED && (LIMIT..=LIMIT + IMAGE_LIMITS.len() as i32).contains(&id) => {
            choose_limit(&app, (id - LIMIT).checked_sub(1).filter(|i| *i >= 0).map(|i| IMAGE_LIMITS[i as usize]));
        }
        _ if code == BN_CLICKED && (THEME..THEME + theme::choices().len() as i32).contains(&id) => {
            if let Some((theme, _)) = theme::choices().nth((id - THEME) as usize) {
                report(app.set_theme(theme));
                show_theme(&app.settings().theme);
            }
        }
        CLEAR if code == BN_CLICKED => {
            if ask(lang::text().clear_confirm) {
                report(app.clear_history());
                refresh_disk();
            }
        }
        PROGRAMS if code == LBN_SELCHANGE => update_remove_button(),
        REMOVE if code == BN_CLICKED => {
            let selected = send(PROGRAMS, LB_GETCURSEL, 0, 0);
            let mut programs = app.settings().excluded_programs;
            if selected >= 0 && (selected as usize) < programs.len() {
                programs.remove(selected as usize);
                report(app.set_excluded_programs(&programs));
                show_programs(&app.settings().excluded_programs, Some(selected as usize));
                let _ = unsafe { SetFocus(Some(control(PROGRAMS))) };
            }
        }
        ADD if code == BN_CLICKED => add_program(&app),
        // Enter: IsDialogMessage turns it into this.
        _ if id == IDOK.0 && unsafe { GetFocus() } == control(NEW_PROGRAM) => add_program(&app),
        _ if id == IDCANCEL.0 => destroy(),
        _ => {}
    }
}

fn add_program(app: &App) {
    let edit = control(NEW_PROGRAM);
    let mut buffer = [0u16; 260];
    let len = unsafe { GetWindowTextW(edit, &mut buffer) } as usize;
    let name = String::from_utf16_lossy(&buffer[..len]);
    if name.trim().is_empty() {
        return;
    }
    let mut programs = app.settings().excluded_programs;
    programs.push(name);
    report(app.set_excluded_programs(&programs));
    let saved = app.settings().excluded_programs;
    show_programs(&saved, Some(saved.len().saturating_sub(1)));
    let _ = unsafe { SetWindowTextW(edit, w!("")) };
}

fn choose_limit(app: &App, days: Option<u32>) {
    if app.settings().image_limit_days == days {
        return;
    }
    let over = days.map_or(0, |d| app.store().count_images_before(maintenance::image_cutoff(d)).unwrap_or(0));
    // Removing history needs a clear yes.
    let confirmed = over == 0
        || ask(&(lang::text().limit_confirm)(&format::count(over), days.unwrap_or_default()));
    if confirmed {
        report(app.set_image_limit(days).map(|_| ()));
        refresh_disk();
    }
    show_limit(app.settings().image_limit_days);
}

// ---------------------------------------------------------------- choosing a shortcut

fn set_capturing(on: bool) {
    with(|s| s.capturing = on);
    let label = if on { lang::text().cancel } else { lang::text().shortcut_change };
    let _ = unsafe { SetWindowTextW(control(SHORTCUT), &HSTRING::from(label)) };
    let _ = unsafe { InvalidateRect(Some(control(SHORTCUT)), None, false) };
    redraw();
}

/// The current shortcut was pressed. Returns whether it was the answer to «Pulsa la combinación…».
pub fn shortcut_pressed() -> bool {
    let capturing = with(|s| s.capturing) == Some(true);
    if capturing {
        set_capturing(false);
    }
    capturing
}

/// Keys pressed while waiting for a shortcut.
fn capture_key(key: VIRTUAL_KEY) {
    if key == VK_ESCAPE {
        return set_capturing(false);
    }
    let modifier_keys =
        [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];
    if modifier_keys.contains(&key) {
        return; // wait for the main key
    }
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let mut modifiers = HOT_KEY_MODIFIERS(0);
    for (pressed, flag) in [
        (down(VK_CONTROL), MOD_CONTROL),
        (down(VK_MENU), MOD_ALT),
        (down(VK_SHIFT), MOD_SHIFT),
        (down(VK_LWIN) || down(VK_RWIN), MOD_WIN),
    ] {
        if pressed {
            modifiers |= flag;
        }
    }
    let Some(app) = with(|s| s.app.clone()) else { return };
    let error = match Shortcut::from_keys(modifiers, key) {
        Some(shortcut) => app.set_shortcut(shortcut).err(),
        None if modifiers.0 == 0 => {
            // Keep waiting.
            with(|s| s.shortcut_error = lang::text().shortcut_needs_modifier.into());
            return redraw();
        }
        None => Some(lang::text().shortcut_bad_key.into()),
    };
    let label = Shortcut::parse(&app.settings().shortcut).map(|s| s.label());
    with(|s| {
        s.shortcut_error = error.unwrap_or_default();
        if let Some(label) = label {
            s.shortcut_label = label;
        }
    });
    set_capturing(false);
}

/// For the message loop: keys for a new shortcut, and Tab, Enter and arrows between controls.
pub fn handles(message: &MSG) -> bool {
    let Some((window, capturing)) = with(|s| (s.window, s.capturing)) else { return false };
    if message.hwnd != window && !unsafe { IsChild(window, message.hwnd) }.as_bool() {
        return false;
    }
    if capturing {
        match message.message {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                capture_key(VIRTUAL_KEY(message.wParam.0 as u16));
                return true;
            }
            WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => return true,
            _ => {}
        }
    }
    unsafe { IsDialogMessageW(window, message) }.as_bool()
}

// ---------------------------------------------------------------- drawing

fn text_of(control: HWND) -> String {
    let mut buffer = [0u16; 128];
    let len = unsafe { GetWindowTextW(control, &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..len])
}

/// Buttons and the rows of the list of programs.
fn draw_item(item: &DRAWITEMSTRUCT) {
    let area = item.rcItem;
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let is = |state: ODS_FLAGS| item.itemState.0 & state.0 != 0;
    let row = item.CtlType == ODT_LISTBOX;
    if row && item.itemID == u32::MAX {
        return;
    }
    let text = if row {
        let len = send(PROGRAMS, LB_GETTEXTLEN, item.itemID as usize, 0).max(0) as usize;
        let mut buffer = vec![0u16; len + 1];
        send(PROGRAMS, LB_GETTEXT, item.itemID as usize, buffer.as_mut_ptr() as isize);
        String::from_utf16_lossy(&buffer[..len])
    } else {
        text_of(item.hwndItem)
    };
    let danger = item.CtlID == CLEAR as u32;
    let choice = (item.CtlID as i32).checked_sub(THEME).and_then(|i| theme::choices().nth(usize::try_from(i).ok()?));
    with(|s| {
        let factor = 96.0 / s.dpi as f32;
        let full = rect(0.0, 0.0, width as f32 * factor, height as f32 * factor);
        let _ = s.renderer.draw(item.hDC, (area.left, area.top, width, height), s.dpi, |r| {
            r.clear(Some(WHITE));
            if row {
                let selected = is(ODS_SELECTED);
                if selected {
                    r.fill_rounded(full, 5.0, rgba(INK, 1.0));
                }
                let color = rgba(if selected { WHITE } else { INK }, 1.0);
                r.text(&text, Font::Item, rect(8.0, 0.0, full.w - 16.0, full.h), 1, Align::Left, color);
                return;
            }
            if let Some((id, name)) = choice.filter(|_| !row) {
                paint_theme_choice(r, full, name, theme::shown_by(id), s.app.settings().theme == id);
                if is(ODS_FOCUS) && !is(ODS_NOFOCUSRECT) {
                    r.stroke_rounded(full.inset(3.5), 3.0, 1.0, rgba(INK, 0.6));
                }
                return;
            }
            let (back, front) = if danger { (INK, WHITE) } else { (BACK, INK) };
            let strength = if is(ODS_DISABLED) { 0.4 } else { 1.0 };
            r.fill_rounded(full, 6.0, rgba(back, if is(ODS_SELECTED) { 0.8 } else { 1.0 }));
            if is(ODS_FOCUS) && !is(ODS_NOFOCUSRECT) {
                r.stroke_rounded(full.inset(2.5), 4.0, 1.5, rgba(front, 0.8));
            }
            r.text(&text, Font::Button, full, 1, Align::Center, rgba(front, strength));
        });
    });
}

fn on_paint(window: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut ps);
        with(|s| {
            if let Ok(surface) = Surface::new(scale(WIDTH, s.dpi), scale(HEIGHT, s.dpi)) {
                let area = (0, 0, surface.width, surface.height);
                let _ = s.renderer.draw(surface.dc, area, s.dpi, |r| paint(r, s));
                let _ = BitBlt(dc, 0, 0, surface.width, surface.height, Some(surface.dc), 0, 0, SRCCOPY);
            }
        });
        let _ = EndPaint(window, &ps);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT if window() == Some(hwnd) => on_paint(hwnd),
        WM_ERASEBKGND => return LRESULT(1),
        WM_COMMAND => on_command((wparam.0 & 0xffff) as i32, (wparam.0 >> 16 & 0xffff) as u32),
        WM_DRAWITEM => {
            draw_item(unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) });
            return LRESULT(1);
        }
        // Check boxes, radio buttons and the list sit on white; the text box on grey.
        WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            let on_grey = msg == WM_CTLCOLOREDIT;
            let Some(brush) = with(|s| if on_grey { s.back } else { s.white }) else { return LRESULT(0) };
            let dc = HDC(wparam.0 as *mut c_void);
            unsafe {
                SetTextColor(dc, colorref(INK));
                SetBkColor(dc, colorref(if on_grey { BACK } else { WHITE }));
            }
            return LRESULT(brush.0 as isize);
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                if with(|s| s.capturing) == Some(true) {
                    set_capturing(false);
                }
            } else if window().is_some() {
                refresh_disk();
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        WM_DPICHANGED => {
            let area = unsafe { *(lparam.0 as *const RECT) };
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            let _ = unsafe {
                SetWindowPos(hwnd, None, area.left, area.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE)
            };
            set_dpi((wparam.0 & 0xffff) as u32);
        }
        WM_NCDESTROY => {
            if let Some(state) = STATE.with(|s| s.try_borrow_mut().ok()?.take()) {
                unsafe {
                    for font in state.fonts {
                        let _ = DeleteObject(font.into());
                    }
                    let _ = DeleteObject(state.white.into());
                    let _ = DeleteObject(state.back.into());
                }
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

    #[test]
    fn controls_stay_inside_their_card_without_touching() {
        let places = places();
        for (i, (id, a)) in places.iter().enumerate() {
            let inside = (0..=THEMES_CARD).any(|c| {
                let c = card(c);
                a.x >= c.x && a.y >= c.y && a.x + a.w <= c.x + c.w && a.y + a.h <= c.y + c.h
            });
            assert!(inside && a.w > 0.0 && a.h > 0.0, "control {id}");
            for (other, b) in &places[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "controls {id} and {other}");
            }
        }
    }

    /// Every text fits in its place, in every language.
    #[test]
    fn texts_fit() {
        let r = Renderer::new(false).unwrap();
        let places = places();
        let width = |id: i32| places.iter().find(|p| p.0 == id).unwrap().1.w;
        for t in lang::ALL {
            // The box of a check or radio button takes about 20 pixels.
            let mut controls = vec![
                (SHORTCUT, t.shortcut_change.to_string(), 12.0),
                (SHORTCUT, t.cancel.to_string(), 12.0),
                (AUTOSTART, t.autostart.to_string(), 24.0),
                (LIMIT, t.never.to_string(), 24.0),
                (CLEAR, t.clear.to_string(), 12.0),
                (REMOVE, t.remove.to_string(), 12.0),
                (ADD, t.add.to_string(), 12.0),
            ];
            controls.extend(IMAGE_LIMITS.iter().map(|&d| (LIMIT, (t.days)(d), 24.0)));
            for (id, text, margin) in controls {
                assert!(r.text_width(&text, Font::Button) + margin <= width(id), "{}: {text}", t.code);
            }
            for (index, title, help) in [
                (0, t.shortcut, t.shortcut_taken),
                (0, t.shortcut, t.shortcut_needs_modifier),
                (0, t.shortcut, t.shortcut_bad_key),
                (1, t.start, ""),
                (2, t.limit, t.limit_help),
                (3, t.history, ""),
                (4, t.excluded, t.excluded_help),
                (THEMES_CARD, t.theme, t.theme_help),
            ] {
                let room = card(index).w - 32.0;
                assert!(r.text_width(title, Font::Group) <= room, "{}: {title}", t.code);
                let lines = if index == 0 { 1 } else { 2 };
                assert!(r.lines(help, Font::Help, room) <= lines, "{}: {help}", t.code);
            }
        }
    }

    /// Picture of the window, without showing it on screen or taking the focus:
    /// `$env:CLIPARIUM_SHOT = "settings.png"; cargo test settings_picture -- --ignored`
    /// (in English with `$env:CLIPARIUM_LANG = "en"`)
    #[test]
    #[ignore = "saves a picture"]
    fn settings_picture() {
        let code = std::env::var("CLIPARIUM_LANG").unwrap_or("es".into());
        lang::with(&code, save_picture);
    }

    fn save_picture() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::for_tests(dir.path());
        super::super::load_control_fonts();
        let window = create(&app, -8000, -8000, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE).unwrap();
        let theme = THEME + 2;
        unsafe {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            SendMessageW(window, WM_COMMAND, Some(WPARAM(theme as usize)), None);
            assert_eq!(app.settings().theme, "noche");
            assert_eq!(text_of(control(theme)), (lang::text().theme_chosen)(lang::text().themes[1]));
            let mut area = RECT::default();
            GetWindowRect(window, &mut area).unwrap();
            let surface = Surface::new(area.right - area.left, area.bottom - area.top).unwrap();
            // Off screen, this is what paints the controls. With PW_RENDERFULLCONTENT the last one may be missing.
            assert!(PrintWindow(window, surface.dc, PRINT_WINDOW_FLAGS(0)).as_bool());
            let pixels: Vec<u8> =
                surface.pixels().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
            let path = std::env::var_os("CLIPARIUM_SHOT").expect("CLIPARIUM_SHOT");
            let picture = ::image::RgbaImage::from_raw(surface.width as u32, surface.height as u32, pixels);
            picture.unwrap().save(path).unwrap();
        }
        destroy();
    }
}
