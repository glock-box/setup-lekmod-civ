//! Native Win32 GUI (no GPU / OpenGL / Direct3D dependency).
use crate::manifest::Manifest;
use std::path::PathBuf;

#[cfg(not(windows))]
pub fn run_gui(_manifest: Manifest, _source: String, _data_dir: Option<PathBuf>) -> Result<(), String> {
    eprintln!("GUI is Windows-only; use CLI flags");
    Err("GUI is Windows-only; use CLI flags".into())
}

#[cfg(windows)]
pub use win::run_gui;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::custom::{self, CustomModpackRequest, CustomTarget};
    use crate::installer::{default_data_dir, install, load_state, uninstall, InstallRequest, InstallState};
    use crate::steam::{detect_civ5_path, validate_civ5_path};
    use crate::ui_check::{detect_eui_folder, UiMode};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{InitCommonControlsEx, INITCOMMONCONTROLSEX};
    use windows_sys::Win32::UI::HiDpi::{
        GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::Controls::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    const SS_LEFT: u32 = 0;

    const WM_APP_LOG: u32 = WM_APP + 1;
    const WM_APP_DONE: u32 = WM_APP + 2;

    const ID_CIV_EDIT: i32 = 101;
    const ID_DETECT: i32 = 102;
    const ID_BROWSE: i32 = 103;
    const ID_LEKMOD: i32 = 104;
    const ID_MAP_BASE: i32 = 200; // + index
    const ID_MAP_REMOVE: i32 = 260;
    const ID_UI: i32 = 105;
    const ID_CUSTOM_ENABLE: i32 = 106;
    const ID_CUSTOM_LOCAL: i32 = 107;
    const ID_CUSTOM_ONLINE: i32 = 108;
    const ID_CUSTOM_PATH: i32 = 109;
    const ID_BROWSE_FOLDER: i32 = 110;
    const ID_BROWSE_ZIP: i32 = 111;
    const ID_CUSTOM_TARGET: i32 = 112;
    const ID_INSTALL: i32 = 113;
    const ID_UNINSTALL: i32 = 114;
    const ID_LOG: i32 = 115;
    const ID_WARNING: i32 = 116;
    const ID_PATH_STATUS: i32 = 117;
    const ID_STATUS: i32 = 118;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Ctl {
        hwnd: HWND,
        // layout in logical (96-dpi) units
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    struct App {
        manifest: Manifest,
        data_dir: PathBuf,
        state: InstallState,
        hwnd: HWND,
        font: HFONT,
        bold: HFONT,
        dpi: u32,
        ctls: Vec<Ctl>,
        map_checks: Vec<(HWND, String)>,
        busy: bool,
        warning_brush: HBRUSH,
    }

    unsafe fn create(
        app: &mut App,
        class: &str,
        text: &str,
        style: u32,
        ex: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        id: i32,
        hinst: HINSTANCE,
    ) -> HWND {
        let hwnd = CreateWindowExW(
            ex,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            app.hwnd,
            id as usize as HMENU_LIKE,
            hinst,
            std::ptr::null(),
        );
        SendMessageW(hwnd, WM_SETFONT, app.font as usize, 1);
        app.ctls.push(Ctl { hwnd, x, y, w, h });
        hwnd
    }

    #[allow(non_camel_case_types)]
    type HMENU_LIKE = windows_sys::Win32::UI::WindowsAndMessaging::HMENU;

    unsafe fn layout(app: &App) {
        let s = |v: i32| (v * app.dpi as i32 + 48) / 96;
        for c in &app.ctls {
            MoveWindow(c.hwnd, s(c.x), s(c.y), s(c.w), s(c.h), 1);
        }
    }

    unsafe fn get_text(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    unsafe fn set_text(hwnd: HWND, s: &str) {
        SetWindowTextW(hwnd, wide(s).as_ptr());
    }

    unsafe fn checked(hwnd: HWND) -> bool {
        SendMessageW(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
    }

    unsafe fn set_checked(hwnd: HWND, on: bool) {
        SendMessageW(hwnd, BM_SETCHECK, if on { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
    }

    unsafe fn combo_sel(hwnd: HWND) -> i32 {
        SendMessageW(hwnd, CB_GETCURSEL, 0, 0) as i32
    }

    unsafe fn enable(hwnd: HWND, on: bool) {
        EnableWindow(hwnd, on as i32);
    }

    unsafe fn child(app: &App, id: i32) -> HWND {
        GetDlgItem(app.hwnd, id)
    }

    unsafe fn append_log(app: &App, line: &str) {
        let log = child(app, ID_LOG);
        let len = GetWindowTextLengthW(log) as usize;
        SendMessageW(log, EM_SETSEL, len, len as isize);
        let text = format!("{line}\r\n");
        SendMessageW(log, EM_REPLACESEL, 0, wide(&text).as_ptr() as isize);
        SendMessageW(log, EM_SCROLLCARET, 0, 0);
    }

    unsafe fn update_path_status(app: &App) {
        let p = get_text(child(app, ID_CIV_EDIT));
        let label = child(app, ID_PATH_STATUS);
        match validate_civ5_path(Path::new(p.trim())) {
            Ok(()) => {
                let eui = detect_eui_folder(Path::new(p.trim()));
                let msg = match eui {
                    Some(f) => format!("Valid Civ V folder (EUI detected: Assets\\DLC\\{f})"),
                    None => "Valid Civ V folder (Standard UI detected)".to_string(),
                };
                set_text(label, &msg);
            }
            Err(e) => set_text(label, &e),
        }
        update_buttons(app);
    }

    unsafe fn has_managed_state(app: &App) -> bool {
        app.state.active_lekmod.is_some()
            || !app.state.installed_lekmaps.is_empty()
            || !app.state.backups.is_empty()
            || !app.state.custom_modpacks.is_empty()
    }

    unsafe fn update_buttons(app: &App) {
        let p = get_text(child(app, ID_CIV_EDIT));
        let valid = validate_civ5_path(Path::new(p.trim())).is_ok();
        enable(child(app, ID_INSTALL), !app.busy && valid);
        enable(child(app, ID_UNINSTALL), !app.busy && has_managed_state(app));
        enable(child(app, ID_DETECT), !app.busy);
        enable(child(app, ID_BROWSE), !app.busy);
    }

    unsafe fn update_custom_controls(app: &App) {
        let on = checked(child(app, ID_CUSTOM_ENABLE)) && !app.busy;
        let local = checked(child(app, ID_CUSTOM_LOCAL));
        for id in [
            ID_CUSTOM_LOCAL,
            ID_CUSTOM_ONLINE,
            ID_CUSTOM_PATH,
            ID_CUSTOM_TARGET,
            ID_WARNING,
        ] {
            enable(child(app, id), on);
        }
        enable(child(app, ID_BROWSE_FOLDER), on && local);
        enable(child(app, ID_BROWSE_ZIP), on && local);
    }

    unsafe fn set_busy(app: &mut App, busy: bool) {
        app.busy = busy;
        update_buttons(app);
        update_custom_controls(app);
        for (h, _) in &app.map_checks {
            enable(*h, !busy);
        }
        for id in [ID_MAP_REMOVE, ID_LEKMOD, ID_UI, ID_CIV_EDIT, ID_CUSTOM_ENABLE] {
            enable(child(app, id), !busy);
        }
        if !busy {
            update_custom_controls(app);
        }
    }

    unsafe fn make_font(bold: bool) -> HFONT {
        let mut ncm: NONCLIENTMETRICSW = std::mem::zeroed();
        ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            ncm.cbSize,
            &mut ncm as *mut _ as *mut c_void,
            0,
        );
        let mut lf = ncm.lfMessageFont;
        if ok == 0 {
            lf = std::mem::zeroed();
            lf.lfHeight = -12;
            for (i, c) in "Segoe UI".encode_utf16().enumerate() {
                lf.lfFaceName[i] = c;
            }
        }
        if bold {
            lf.lfWeight = FW_BOLD as i32;
        }
        let f = CreateFontIndirectW(&lf);
        if f.is_null() {
            GetStockObject(DEFAULT_GUI_FONT) as HFONT
        } else {
            f
        }
    }

    unsafe fn build_controls(app: &mut App, hinst: HINSTANCE) {
        let label = |app: &mut App, text: &str, x, y, w, h| {
            create(app, "STATIC", text, SS_LEFT, 0, x, y, w, h, -1, hinst)
        };
        let heading = |app: &mut App, text: &str, y: i32| {
            let h = create(app, "STATIC", text, SS_LEFT, 0, 16, y, 580, 18, -1, hinst);
            SendMessageW(h, WM_SETFONT, app.bold as usize, 1);
        };

        heading(app, "LEKMOD & Lekmap Installer for Civilization V", 10);

        // 1. Civ V folder
        heading(app, "1. Civilization V folder", 38);
        create(app, "EDIT", "", ES_AUTOHSCROLL as u32 | WS_TABSTOP, WS_EX_CLIENTEDGE, 16, 58, 420, 24, ID_CIV_EDIT, hinst);
        create(app, "BUTTON", "Detect", BS_PUSHBUTTON as u32 | WS_TABSTOP, 0, 442, 58, 76, 24, ID_DETECT, hinst);
        create(app, "BUTTON", "Browse...", BS_PUSHBUTTON as u32 | WS_TABSTOP, 0, 524, 58, 80, 24, ID_BROWSE, hinst);
        create(app, "STATIC", "", SS_LEFT, 0, 16, 85, 588, 18, ID_PATH_STATUS, hinst);

        // 2. LEKMOD version
        heading(app, "2. LEKMOD version (one active at a time)", 110);
        let combo = create(
            app,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP | WS_VSCROLL,
            0,
            16,
            130,
            360,
            300,
            ID_LEKMOD,
            hinst,
        );
        SendMessageW(combo, CB_ADDSTRING, 0, wide("(None) - don't install / change LEKMOD").as_ptr() as isize);
        let mut sel = 0i32;
        let default = app.manifest.default_lekmod_id().unwrap_or("").to_string();
        for (i, e) in app.manifest.lekmod.iter().enumerate() {
            let text = if e.release_date.is_empty() {
                e.name.clone()
            } else {
                format!("{} ({})", e.name, e.release_date)
            };
            SendMessageW(combo, CB_ADDSTRING, 0, wide(&text).as_ptr() as isize);
            if e.id == default {
                sel = i as i32 + 1;
            }
        }
        SendMessageW(combo, CB_SETCURSEL, sel as usize, 0);

        // 3. Lekmap
        heading(app, "3. Lekmap packs (optional, latest on by default)", 164);
        let defaults = app.manifest.default_lekmap_ids();
        let maps = app.manifest.lekmap.clone();
        let mut x = 16;
        for (i, e) in maps.iter().enumerate() {
            let h = create(
                app,
                "BUTTON",
                &e.name,
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
                0,
                x,
                184,
                120,
                22,
                ID_MAP_BASE + i as i32,
                hinst,
            );
            if defaults.iter().any(|d| d.eq_ignore_ascii_case(&e.id)) {
                set_checked(h, true);
            }
            app.map_checks.push((h, e.id.clone()));
            x += 124;
        }
        create(
            app,
            "BUTTON",
            "Remove Lekmap packs installed by this installer",
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            0,
            16,
            208,
            400,
            22,
            ID_MAP_REMOVE,
            hinst,
        );

        // 4. UI mode
        heading(app, "4. UI setup", 238);
        let ui = create(
            app,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP | WS_VSCROLL,
            0,
            16,
            258,
            260,
            160,
            ID_UI,
            hinst,
        );
        for t in ["Auto (ui_check.bat)", "Standard UI", "EUI"] {
            SendMessageW(ui, CB_ADDSTRING, 0, wide(t).as_ptr() as isize);
        }
        SendMessageW(ui, CB_SETCURSEL, 0, 0);

        // 5. Custom modpack
        create(
            app,
            "BUTTON",
            "Install custom modpack (optional)",
            BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
            0,
            16,
            292,
            300,
            22,
            ID_CUSTOM_ENABLE,
            hinst,
        );
        let warn = create(
            app,
            "STATIC",
            "Warning: Make sure you trust this source.",
            SS_LEFT,
            0,
            320,
            294,
            284,
            20,
            ID_WARNING,
            hinst,
        );
        SendMessageW(warn, WM_SETFONT, app.bold as usize, 1);
        create(
            app,
            "BUTTON",
            "Local folder or ZIP",
            BS_AUTORADIOBUTTON as u32 | WS_GROUP | WS_TABSTOP,
            0,
            32,
            318,
            150,
            22,
            ID_CUSTOM_LOCAL,
            hinst,
        );
        create(app, "BUTTON", "Online URL", BS_AUTORADIOBUTTON as u32 | WS_TABSTOP, 0, 190, 318, 120, 22, ID_CUSTOM_ONLINE, hinst);
        set_checked(child(app, ID_CUSTOM_LOCAL), true);
        create(app, "EDIT", "", ES_AUTOHSCROLL as u32 | WS_TABSTOP, WS_EX_CLIENTEDGE, 32, 344, 330, 24, ID_CUSTOM_PATH, hinst);
        create(app, "BUTTON", "Browse Folder...", BS_PUSHBUTTON as u32 | WS_TABSTOP, 0, 368, 344, 116, 24, ID_BROWSE_FOLDER, hinst);
        create(app, "BUTTON", "Browse ZIP...", BS_PUSHBUTTON as u32 | WS_TABSTOP, 0, 490, 344, 114, 24, ID_BROWSE_ZIP, hinst);
        label(app, "Install into:", 32, 378, 80, 20);
        let tgt = create(
            app,
            "COMBOBOX",
            "",
            CBS_DROPDOWNLIST as u32 | WS_TABSTOP,
            0,
            116,
            374,
            160,
            120,
            ID_CUSTOM_TARGET,
            hinst,
        );
        SendMessageW(tgt, CB_ADDSTRING, 0, wide("Assets\\DLC").as_ptr() as isize);
        SendMessageW(tgt, CB_ADDSTRING, 0, wide("Assets\\Maps").as_ptr() as isize);
        SendMessageW(tgt, CB_SETCURSEL, 0, 0);

        // 6. Actions
        let inst = create(
            app,
            "BUTTON",
            "Install / Switch",
            BS_DEFPUSHBUTTON as u32 | WS_TABSTOP,
            0,
            16,
            410,
            150,
            32,
            ID_INSTALL,
            hinst,
        );
        let _ = inst;
        create(
            app,
            "BUTTON",
            "Uninstall & Restore",
            BS_PUSHBUTTON as u32 | WS_TABSTOP,
            0,
            176,
            410,
            170,
            32,
            ID_UNINSTALL,
            hinst,
        );
        create(app, "STATIC", "Ready.", SS_LEFT, 0, 356, 418, 248, 20, ID_STATUS, hinst);

        // 7. Log
        label(app, "Log", 16, 450, 100, 18);
        create(
            app,
            "EDIT",
            "",
            ES_MULTILINE as u32 | ES_READONLY as u32 | WS_VSCROLL | ES_AUTOVSCROLL as u32,
            WS_EX_CLIENTEDGE,
            16,
            470,
            588,
            150,
            ID_LOG,
            hinst,
        );

        // Pre-fill Civ V path
        let detected = if !app.state.civ5_path.is_empty()
            && validate_civ5_path(Path::new(&app.state.civ5_path)).is_ok()
        {
            app.state.civ5_path.clone()
        } else {
            detect_civ5_path().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
        };
        set_text(child(app, ID_CIV_EDIT), &detected);
        if let Some(ref active) = app.state.active_lekmod {
            append_log(app, &format!("Currently installed by this installer: LEKMOD {}", active.id));
        }
        for c in &app.state.custom_modpacks {
            append_log(app, &format!("Custom modpack installed: {} (Assets\\{})", c.folder, if c.target == "maps" { "Maps" } else { "DLC" }));
        }
        update_path_status(app);
        update_custom_controls(app);
    }

    unsafe fn start_install(app: &mut App) {
        let civ5 = PathBuf::from(get_text(child(app, ID_CIV_EDIT)).trim());
        if let Err(e) = validate_civ5_path(&civ5) {
            set_text(child(app, ID_STATUS), &format!("Error: {e}"));
            return;
        }
        let lsel = combo_sel(child(app, ID_LEKMOD));
        let lekmod_id = if lsel <= 0 {
            None
        } else {
            app.manifest.lekmod.get((lsel - 1) as usize).map(|e| e.id.clone())
        };
        let remove_lekmap = checked(child(app, ID_MAP_REMOVE));
        let lekmap_ids: Vec<String> = if remove_lekmap {
            Vec::new()
        } else {
            app.map_checks.iter().filter(|(h, _)| checked(*h)).map(|(_, id)| id.clone()).collect()
        };
        let ui_mode = match combo_sel(child(app, ID_UI)) {
            1 => UiMode::Standard,
            2 => UiMode::Eui,
            _ => UiMode::Auto,
        };
        let custom_modpack = if checked(child(app, ID_CUSTOM_ENABLE)) {
            let source = get_text(child(app, ID_CUSTOM_PATH)).trim().to_string();
            if let Err(e) = custom::classify_source(&source) {
                set_text(child(app, ID_STATUS), &format!("Error: {e}"));
                append_log(app, &format!("Error: {e}"));
                return;
            }
            let target = if combo_sel(child(app, ID_CUSTOM_TARGET)) == 1 {
                CustomTarget::Maps
            } else {
                CustomTarget::Dlc
            };
            Some(CustomModpackRequest { source, target })
        } else {
            None
        };
        if lekmod_id.is_none() && lekmap_ids.is_empty() && !remove_lekmap && custom_modpack.is_none() {
            set_text(child(app, ID_STATUS), "Nothing selected.");
            return;
        }
        let req = InstallRequest {
            civ5_path: civ5,
            lekmod_id,
            lekmap_ids,
            remove_lekmap,
            ui_mode,
            skip_ui_check: false,
            local_lekmod_zip: None,
            local_lekmap_zips: HashMap::new(),
            data_dir: app.data_dir.clone(),
            custom_modpack: custom_modpack.clone(),
        };
        if let Some(ref c) = custom_modpack {
            append_log(app, &format!("WARNING: custom modpack from {}. {}", c.source, custom::TRUST_WARNING));
        }
        set_text(child(app, ID_STATUS), "Installing...");
        set_busy(app, true);

        let manifest = app.manifest.clone();
        let hwnd = app.hwnd as usize;
        std::thread::spawn(move || {
            let h = hwnd as HWND;
            let mut log = |line: &str| post_log(h, line);
            let res = install(&manifest, &req, &mut log)
                .map(|()| "Install complete. Launch Civ V and check Multiplayer for LEKMOD.".to_string());
            post_done(h, res);
        });
    }

    unsafe fn start_uninstall(app: &mut App) {
        let civ5 = get_text(child(app, ID_CIV_EDIT)).trim().to_string();
        let civ5 = if civ5.is_empty() { None } else { Some(PathBuf::from(civ5)) };
        let data_dir = app.data_dir.clone();
        set_text(child(app, ID_STATUS), "Uninstalling & restoring backups...");
        set_busy(app, true);
        let hwnd = app.hwnd as usize;
        std::thread::spawn(move || {
            let h = hwnd as HWND;
            let mut log = |line: &str| post_log(h, line);
            let res = uninstall(civ5.as_deref(), &data_dir, &mut log)
                .map(|()| "Uninstall complete. Backed-up files restored.".to_string());
            post_done(h, res);
        });
    }

    fn post_log(hwnd: HWND, line: &str) {
        let boxed = Box::into_raw(Box::new(line.to_string()));
        unsafe {
            if PostMessageW(hwnd, WM_APP_LOG, 0, boxed as isize) == 0 {
                drop(Box::from_raw(boxed));
            }
        }
    }

    fn post_done(hwnd: HWND, res: Result<String, String>) {
        let boxed = Box::into_raw(Box::new(res));
        unsafe {
            if PostMessageW(hwnd, WM_APP_DONE, 0, boxed as isize) == 0 {
                drop(Box::from_raw(boxed));
            }
        }
    }

    unsafe fn pick_folder(_app: &App, title: &str) -> Option<String> {
        rfd::FileDialog::new()
            .set_title(title)
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
    }

    unsafe fn on_command(app: &mut App, id: i32, code: u32) {
        match id {
            ID_DETECT if code == BN_CLICKED => {
                match detect_civ5_path() {
                    Some(p) => set_text(child(app, ID_CIV_EDIT), &p.to_string_lossy()),
                    None => set_text(child(app, ID_STATUS), "Could not auto-detect Civ V; use Browse..."),
                }
                update_path_status(app);
            }
            ID_BROWSE if code == BN_CLICKED => {
                if let Some(p) = pick_folder(app, "Select Sid Meier's Civilization V folder") {
                    set_text(child(app, ID_CIV_EDIT), &p);
                    update_path_status(app);
                }
            }
            ID_CIV_EDIT if code == EN_CHANGE => update_path_status(app),
            ID_CUSTOM_ENABLE | ID_CUSTOM_LOCAL | ID_CUSTOM_ONLINE if code == BN_CLICKED => {
                update_custom_controls(app)
            }
            ID_BROWSE_FOLDER if code == BN_CLICKED => {
                if let Some(p) = pick_folder(app, "Select custom modpack folder") {
                    set_text(child(app, ID_CUSTOM_PATH), &p);
                }
            }
            ID_BROWSE_ZIP if code == BN_CLICKED => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Select custom modpack ZIP")
                    .add_filter("ZIP", &["zip"])
                    .pick_file()
                {
                    set_text(child(app, ID_CUSTOM_PATH), &p.to_string_lossy());
                }
            }
            ID_MAP_REMOVE if code == BN_CLICKED => {
                let rm = checked(child(app, ID_MAP_REMOVE));
                for (h, _) in &app.map_checks {
                    enable(*h, !rm && !app.busy);
                }
            }
            ID_INSTALL if code == BN_CLICKED => start_install(app),
            ID_UNINSTALL if code == BN_CLICKED => start_uninstall(app),
            _ => {}
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_NCCREATE {
            let cs = lparam as *const CREATESTRUCTW;
            let app = (*cs).lpCreateParams as *mut App;
            (*app).hwnd = hwnd;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, app as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let app = &mut *ptr;
        match msg {
            WM_COMMAND => {
                let id = (wparam & 0xffff) as i32;
                let code = ((wparam >> 16) & 0xffff) as u32;
                on_command(app, id, code);
                0
            }
            WM_CTLCOLORSTATIC => {
                let ctl = lparam as HWND;
                let hdc = wparam as HDC;
                if ctl == child(app, ID_WARNING) {
                    SetTextColor(hdc, 0x0000_55CC); // amber/red (BGR)
                    SetBkMode(hdc, TRANSPARENT as i32);
                    return GetSysColorBrush(COLOR_BTNFACE) as isize;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_APP_LOG => {
                let s = Box::from_raw(lparam as *mut String);
                append_log(app, &s);
                0
            }
            WM_APP_DONE => {
                let res = Box::from_raw(lparam as *mut Result<String, String>);
                app.state = load_state(&app.data_dir);
                match *res {
                    Ok(m) => {
                        set_text(child(app, ID_STATUS), &m);
                        append_log(app, &m);
                    }
                    Err(e) => {
                        set_text(child(app, ID_STATUS), &format!("Error: {e}"));
                        append_log(app, &format!("ERROR: {e}"));
                    }
                }
                set_busy(app, false);
                0
            }
            WM_DPICHANGED => {
                app.dpi = (wparam & 0xffff) as u32;
                let r = &*(lparam as *const RECT);
                SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                layout(app);
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run_gui(manifest: Manifest, _source: String, data_dir: Option<PathBuf>) -> Result<(), String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: 0x0000_FFFF,
            };
            InitCommonControlsEx(&icc);

            let hinst = GetModuleHandleW(std::ptr::null());
            let class_name = wide("LekmodSetupWindow");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: LoadIconW(std::ptr::null_mut(), IDI_APPLICATION),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 {
                return Err("RegisterClassW failed".into());
            }

            let data_dir = data_dir.unwrap_or_else(default_data_dir);
            let mut app = Box::new(App {
                state: load_state(&data_dir),
                manifest,
                data_dir,
                hwnd: std::ptr::null_mut(),
                font: std::ptr::null_mut(),
                bold: std::ptr::null_mut(),
                dpi: 96,
                ctls: Vec::new(),
                map_checks: Vec::new(),
                busy: false,
                warning_brush: std::ptr::null_mut(),
            });
            let _ = &app.warning_brush;
            let _ = COLORREF_DUMMY;

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let dpi = GetDpiForSystem();
            app.dpi = if dpi == 0 { 96 } else { dpi };
            let s = |v: i32| (v * app.dpi as i32 + 48) / 96;
            let mut rect = RECT { left: 0, top: 0, right: s(620), bottom: s(632) };
            AdjustWindowRectEx(&mut rect, style, 0, 0);
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            let sx = GetSystemMetrics(SM_CXSCREEN);
            let sy = GetSystemMetrics(SM_CYSCREEN);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                wide("LEKMOD Installer for Civilization V").as_ptr(),
                style | WS_CLIPCHILDREN,
                ((sx - w) / 2).max(0),
                ((sy - h) / 2).max(0),
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                &mut *app as *mut App as *const c_void,
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed".into());
            }
            app.font = make_font(false);
            app.bold = make_font(true);
            build_controls(&mut app, hinst);
            layout(&app);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if IsDialogMessageW(hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            Ok(())
        }
    }

    const COLORREF_DUMMY: COLORREF = 0;
}
