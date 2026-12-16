#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use flint_core::{engine::Engine, message::Message, msg};
mod backend;
mod preferences;
mod updates;
use backend::Core;
use preferences::{Language, PreferenceStore, Preferences, Theme};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State,
};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt;
use updates::{UpdateStatus, Updates};

struct NativeMenu {
    show: MenuItem<tauri::Wry>,
    start_all: MenuItem<tauri::Wry>,
    stop_all: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
    /// "Updates available (N)", in the menu only while N > 0.
    updates: MenuItem<tauri::Wry>,
    menu: Menu<tauri::Wry>,
    updates_shown: std::sync::Mutex<usize>,
}
/// Show or hide the tray's "Updates available" entry for `count` services.
fn update_tray_updates(app: &tauri::AppHandle, count: usize) {
    let Some(menu) = app.try_state::<NativeMenu>() else {
        return;
    };
    let locale = app
        .try_state::<PreferenceStore>()
        .map(|s| s.get().locale)
        .unwrap_or_else(|| "en".into());
    let mut shown = menu.updates_shown.lock().unwrap();
    let text =
        preferences::text(&locale, "有可用更新（{count}）").replace("{count}", &count.to_string());
    let _ = menu.updates.set_text(text);
    match (*shown > 0, count > 0) {
        (false, true) => {
            let _ = menu.menu.insert(&menu.updates, 0);
        }
        (true, false) => {
            let _ = menu.menu.remove(&menu.updates);
        }
        _ => {}
    }
    *shown = count;
}
fn update_language(app: &tauri::AppHandle, prefs: &Preferences) -> Result<(), Message> {
    let menu = app.state::<NativeMenu>();
    menu.show
        .set_text(preferences::text(&prefs.locale, "打开 Flint"))
        .map_err(Message::raw)?;
    menu.start_all
        .set_text(preferences::text(&prefs.locale, "全部启动"))
        .map_err(Message::raw)?;
    menu.stop_all
        .set_text(preferences::text(&prefs.locale, "全部停止"))
        .map_err(Message::raw)?;
    menu.quit
        .set_text(preferences::text(&prefs.locale, "停止服务并退出"))
        .map_err(Message::raw)?;
    {
        let count = updates_count(app);
        // Re-render the entry in the new language.
        let text = preferences::text(&prefs.locale, "有可用更新（{count}）")
            .replace("{count}", &count.to_string());
        menu.updates.set_text(text).map_err(Message::raw)?;
    }
    if let Some(tray) = app.tray_by_id("flint") {
        tray.set_tooltip(Some(preferences::text(&prefs.locale, "Flint · 本地服务")))
            .map_err(Message::raw)?;
    }
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_title(&preferences::text(&prefs.locale, "Flint · 本地服务"))
            .map_err(Message::raw)?;
    }
    app.emit("preferences-changed", prefs).map_err(Message::raw)
}
#[tauri::command]
fn get_preferences(
    app: tauri::AppHandle,
    store: State<PreferenceStore>,
    system_locale: String,
) -> Result<Preferences, Message> {
    let prefs = store.set(None, &system_locale).map_err(Message::raw)?;
    update_language(&app, &prefs)?;
    Ok(prefs)
}
#[tauri::command]
fn set_language(
    app: tauri::AppHandle,
    store: State<PreferenceStore>,
    language: Language,
    system_locale: String,
) -> Result<Preferences, Message> {
    let prefs = store
        .set(Some(language), &system_locale)
        .map_err(Message::raw)?;
    update_language(&app, &prefs)?;
    Ok(prefs)
}
#[tauri::command]
fn set_check_updates(
    app: tauri::AppHandle,
    store: State<PreferenceStore>,
    enabled: bool,
) -> Result<Preferences, Message> {
    let prefs = store.set_check_updates(enabled).map_err(Message::raw)?;
    app.emit("preferences-changed", &prefs)
        .map_err(Message::raw)?;
    Ok(prefs)
}
#[tauri::command]
fn set_theme(
    app: tauri::AppHandle,
    store: State<PreferenceStore>,
    theme: Theme,
) -> Result<Preferences, Message> {
    let prefs = store.set_theme(theme).map_err(Message::raw)?;
    app.emit("preferences-changed", &prefs)
        .map_err(Message::raw)?;
    Ok(prefs)
}
/// Passed by the login item: start in the tray without opening a window.
const HIDDEN_ARG: &str = "--hidden";

/// Whether Flint opens when the user logs in. The operating system's login
/// item (a LaunchAgent on macOS, the Run key on Windows, an XDG autostart
/// entry on Linux) is the only record, so this always reads it.
/// Put the bundled `flint` command on PATH for this user (no admin rights).
#[tauri::command]
fn install_cli() -> Result<flint_platform::cli::Installed, Message> {
    // An AppImage runs from a temporary mount, so a link would break.
    if std::env::var_os("APPIMAGE").is_some() {
        return Err(Message::raw(
            "The AppImage cannot install the flint command. Use the .deb package, \
             or build it with `cargo install --path crates/flint-cli`.",
        ));
    }
    let exe = std::env::current_exe().map_err(Message::raw)?;
    let binary = exe
        .parent()
        .map(|dir| dir.join(flint_platform::cli::NAME))
        .ok_or_else(|| Message::raw("no app folder"))?;
    flint_platform::cli::install(&binary).map_err(Message::raw)
}
#[tauri::command]
fn launch_at_login(app: tauri::AppHandle) -> Result<bool, Message> {
    app.autolaunch().is_enabled().map_err(Message::raw)
}
#[tauri::command]
fn set_launch_at_login(app: tauri::AppHandle, enabled: bool) -> Result<bool, Message> {
    let launcher = app.autolaunch();
    if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(Message::raw)?;
    launcher.is_enabled().map_err(Message::raw)
}
#[tauri::command]
fn update_status(updates: State<Updates>) -> UpdateStatus {
    updates.status()
}
#[tauri::command]
async fn check_for_updates(app: tauri::AppHandle) -> UpdateStatus {
    updates::check(app).await
}
#[tauri::command]
fn open_release_notes(updates: State<Updates>) -> Result<(), Message> {
    let url = updates
        .status()
        .release_url
        .ok_or_else(|| msg!("update.no_release_notes"))?;
    open::that(url).map_err(Message::raw)
}
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), Message> {
    updates::install(app).await
}

/// Every service operation goes through the core's one entry point, the same
/// one the CLI and the local socket use. Runs off the main thread because
/// some requests (removal, starting) block briefly.
/// When another process (`flint serve`) owns the data folder, requests go to
/// it over the local socket instead.
#[tauri::command]
async fn core(
    app: tauri::AppHandle,
    request: serde_json::Value,
) -> Result<serde_json::Value, serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || match app.try_state::<Core>() {
        Some(core) => core.handle(request),
        None => Err(serde_json::to_value(msg!("host_gone")).unwrap_or_default()),
    })
    .await
    .map_err(|e| serde_json::to_value(Message::raw(e)).unwrap_or_default())?
}
/// Write the diagnostics report into `<data>/diagnostics/` and show the
/// folder. Returns the file's path.
#[tauri::command]
fn save_diagnostics(core: State<Core>) -> Result<String, Message> {
    let report = core
        .handle(serde_json::json!({"method": "diagnostics", "params": {"host": "desktop"}}))
        .map_err(remote_error)?;
    let dir = core.root.join("diagnostics");
    std::fs::create_dir_all(&dir).map_err(Message::raw)?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = dir.join(format!("flint-diagnostics-{secs}.txt"));
    std::fs::write(&path, report["text"].as_str().unwrap_or_default()).map_err(Message::raw)?;
    let _ = open::that(&dir);
    Ok(path.display().to_string())
}
/// The guide for coding agents (`flint agent-guide`), as a ready-to-copy skill file.
#[tauri::command]
fn open_agent_guide() -> Result<(), Message> {
    open::that("https://github.com/puzihao2018/Flint/blob/main/docs/EN/AGENT-GUIDE.md")
        .map_err(Message::raw)
}
/// The new-issue page for one of the repository's issue forms: `bug`
/// (default), `tool` (Request a tool) or `install` (a tool failed to
/// install). `tool` pre-fills the form's tool field.
#[tauri::command]
fn open_issue(form: Option<String>, tool: Option<String>) -> Result<(), Message> {
    open::that(issue_url(form.as_deref(), tool.as_deref())).map_err(Message::raw)
}
fn issue_url(form: Option<&str>, tool: Option<&str>) -> String {
    let template = match form {
        Some("tool") => "tool_request.yml",
        Some("install") => "install_failed.yml",
        _ => "bug_report.yml",
    };
    let mut url = format!("https://github.com/puzihao2018/Flint/issues/new?template={template}");
    if let Some(tool) = tool.map(str::trim).filter(|t| !t.is_empty()) {
        url.push_str("&tool=");
        for b in tool.chars().take(80).collect::<String>().bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    url.push(b as char)
                }
                _ => url.push_str(&format!("%{b:02X}")),
            }
        }
    }
    url
}
/// Who manages the services: this app, or a `flint serve` it attached to.
#[tauri::command]
fn host_info(core: State<Core>) -> serde_json::Value {
    core.host()
}
fn remote_error(e: serde_json::Value) -> Message {
    Message::raw(e["message"].as_str().unwrap_or("Flint could not answer"))
}
#[tauri::command]
fn open_service(core: State<Core>, id: String, target: String) -> Result<(), Message> {
    let v = core
        .handle(serde_json::json!({"method": "get", "params": {"id": id}}))
        .map_err(remote_error)?;
    let running = v["status"] == "running";
    match target.as_str() {
        "endpoint" => {
            if !running {
                return Err(msg!("desktop.service_not_ready"));
            }
            open::that(v["endpoint"].as_str().unwrap_or_default()).map_err(Message::raw)
        }
        "docs" => open::that(format!("http://127.0.0.1:{}/docs", v["config"]["port"]))
            .map_err(Message::raw),
        "source" => open_package(v["config"]["recipe"].as_str().unwrap_or_default().into()),
        // A page the package lists under `usage.open`, e.g. "open:0".
        page if page.starts_with("open:") => {
            if !running {
                return Err(msg!("desktop.service_not_ready"));
            }
            let url = page[5..]
                .parse::<usize>()
                .ok()
                .and_then(|n| v["usage"]["open"][n]["url"].as_str().map(str::to_owned))
                .filter(|u| u.starts_with("http://127.0.0.1:"))
                .ok_or_else(|| msg!("desktop.link_unsupported"))?;
            open::that(url).map_err(Message::raw)
        }
        "logs" => {
            let path = core
                .handle(serde_json::json!({"method": "log_path", "params": {"id": id}}))
                .map_err(remote_error)?;
            open::that(path.as_str().unwrap_or_default()).map_err(Message::raw)
        }
        _ => Err(msg!("desktop.link_unsupported")),
    }
}
/// Open a built-in package's upstream project page. Only URLs from the
/// catalog compiled into Flint are opened.
#[tauri::command]
fn open_package(id: String) -> Result<(), Message> {
    let url = flint_core::engine::catalog()
        .into_iter()
        .find(|p| p["id"] == id.as_str())
        .and_then(|p| p["upstream"].as_str().map(str::to_owned))
        .filter(|u| u.starts_with("https://"))
        .ok_or_else(|| msg!("desktop.link_unsupported"))?;
    open::that(url).map_err(Message::raw)
}
#[tauri::command]
fn show_main(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if let Some(w) = app.get_webview_window("tray") {
        let _ = w.hide();
    }
}
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        // Services this app manages stop with it; those of a `flint serve`
        // it attached to keep running.
        if let Some(engine) = app.try_state::<Core>().and_then(|c| c.engine()) {
            engine.shutdown();
        }
        app.exit(0);
    });
}

#[tauri::command]
fn toggle_quick_controls(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("tray") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
        if let Some(rect) = app
            .tray_by_id("flint")
            .and_then(|t| t.rect().ok().flatten())
        {
            let sf = w.scale_factor().unwrap_or(1.0);
            let p = rect.position.to_physical::<f64>(sf);
            let sz = rect.size.to_physical::<f64>(sf);
            let height = w
                .outer_size()
                .map(|s| s.height as f64)
                .unwrap_or(480.0 * sf);
            // The macOS menu bar is at the top; the Windows taskbar and most
            // Linux panels with a tray are at the bottom. Open towards the
            // middle of the screen, inside the monitor.
            let monitor = w
                .current_monitor()
                .ok()
                .flatten()
                .map(|m| (*m.position(), *m.size()));
            let below = match monitor {
                Some((mp, ms)) => p.y - (mp.y as f64) < ms.height as f64 / 2.0,
                None => true,
            };
            let y = if below {
                p.y + sz.height + 6.0
            } else {
                (p.y - height - 6.0).max(0.0)
            };
            let mut x = (p.x + sz.width - 390.0 * sf).max(0.0);
            if let Some((mp, ms)) = monitor {
                x = x.clamp(
                    mp.x as f64,
                    (mp.x as f64 + ms.width as f64 - 390.0 * sf).max(mp.x as f64),
                );
            }
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        }
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Push every core change to the windows as a `core-event`, so they redraw
/// when something happens instead of polling.
fn forward_events(app: tauri::AppHandle, engine: &Engine) {
    let events = engine.subscribe();
    let engine = engine.clone();
    std::thread::spawn(move || {
        let mut updates = usize::MAX;
        for event in events {
            let _ = app.emit("core-event", &event);
            let count = engine.updates().len();
            if count != updates {
                updates = count;
                update_tray_updates(&app, count);
            }
        }
    });
}

/// How many updates the services have, from whichever process manages them.
fn updates_count(app: &tauri::AppHandle) -> usize {
    app.try_state::<Core>()
        .and_then(|c| c.handle(serde_json::json!({"method": "updates"})).ok())
        .and_then(|v| v.as_array().map(Vec::len))
        .unwrap_or(0)
}

/// Run the services from this process: offer them on the socket, follow
/// their events and keep the catalog fresh. `launch` also applies allowed
/// updates and starts the services marked "start with Flint".
fn manage_locally(app: &tauri::AppHandle, engine: Engine, launch: bool) {
    forward_events(app.clone(), &engine);
    if let Some(core) = app.try_state::<Core>() {
        core.serve();
    }
    engine.start_catalog_updates();
    if launch {
        std::thread::spawn(move || {
            // Patch updates the user allowed come first, so services
            // start on the new version.
            engine.apply_auto_updates();
            engine.start_auto_services();
        });
    }
}

/// Follow the `flint serve` this app attached to. When it exits, take the
/// data folder over (or attach to whoever did) and tell the windows, which
/// reload their state.
fn follow_host(app: tauri::AppHandle, uv: PathBuf) {
    std::thread::spawn(move || loop {
        let root = app.state::<Core>().root.clone();
        let mut updates = usize::MAX;
        backend::follow_remote(&root, |event| {
            let _ = app.emit("core-event", &event);
            let count = updates_count(&app);
            if count != updates {
                updates = count;
                update_tray_updates(&app, count);
            }
        });
        // The host went away. Its own shutdown stops its services; give it
        // up to a minute to let go of the folder.
        let core = app.state::<Core>();
        for _ in 0..120 {
            if let Some(engine) = core.take_over(uv.clone()) {
                manage_locally(&app, engine, false);
                let _ = app.emit("host-changed", core.host());
                return;
            }
            if core.reattach() {
                let _ = app.emit("host-changed", core.host());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

fn main() {
    let quitting = Arc::new(AtomicBool::new(false));
    let q = quitting.clone();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // A login item firing while Flint already runs changes nothing.
            if !args.iter().any(|a| a == HIDDEN_ARG) {
                show_main(app.clone())
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("Flint")
                .args([HIDDEN_ARG])
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Updates::new())
        .setup(|app| {
            let root = std::env::var_os("FLINT_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_data_dir()?);
            let uv = app
                .path()
                .resource_dir()?
                .join("resources")
                .join(format!("uv{}", std::env::consts::EXE_SUFFIX));
            let store = PreferenceStore::new(root.clone()).map_err(std::io::Error::other)?;
            let initial = store.get();
            // One host per data folder. The single-instance plugin covers a
            // second copy of the app; when `flint serve` owns the folder,
            // the app attaches to it and shows the same services.
            let core = match Core::open(root.clone(), uv.clone()) {
                Ok(core) => core,
                Err(e) => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.hide();
                    }
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(e.render(&initial.locale))
                        .title("Flint")
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
            };
            app.manage(store);
            let local = core.engine();
            app.manage(core);
            match local {
                Some(engine) => manage_locally(app.handle(), engine, true),
                None => follow_host(app.handle().clone(), uv),
            }
            // Logging out or shutting down sends SIGTERM (or SIGHUP) on macOS
            // and Linux. Stop the services as a quit would, so none is left
            // "interrupted" and blocked from starting with Flint next time.
            let handle = app.handle().clone();
            if let Err(e) = ctrlc::set_handler(move || quit_app(handle.clone())) {
                eprintln!("Flint: cannot watch for termination signals: {e}");
            }
            // The main window is created hidden so a login launch never flashes it.
            if std::env::args().any(|a| a == HIDDEN_ARG) {
                #[cfg(target_os = "macos")]
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            } else {
                show_main(app.handle().clone());
            }
            let tray_window = tauri::WebviewWindowBuilder::new(
                app,
                "tray",
                tauri::WebviewUrl::App("index.html?tray=1".into()),
            )
            .title("Flint")
            .inner_size(390.0, 480.0)
            .decorations(false)
            .resizable(false)
            .visible(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .build()?;
            let tw = tray_window.clone();
            tray_window.on_window_event(move |event| {
                if let tauri::WindowEvent::Focused(false) = event {
                    let _ = tw.hide();
                }
            });
            let show = MenuItem::with_id(
                app,
                "show",
                preferences::text(&initial.locale, "打开 Flint"),
                true,
                None::<&str>,
            )?;
            let start_all = MenuItem::with_id(
                app,
                "start_all",
                preferences::text(&initial.locale, "全部启动"),
                true,
                None::<&str>,
            )?;
            let stop_all = MenuItem::with_id(
                app,
                "stop_all",
                preferences::text(&initial.locale, "全部停止"),
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(
                app,
                "quit",
                preferences::text(&initial.locale, "停止服务并退出"),
                true,
                None::<&str>,
            )?;
            let updates = MenuItem::with_id(app, "updates", "", true, None::<&str>)?;
            let separator = PredefinedMenuItem::separator(app)?;
            let menu = Menu::with_items(app, &[&show, &start_all, &stop_all, &separator, &quit])?;
            app.manage(NativeMenu {
                show,
                start_all,
                stop_all,
                quit,
                updates,
                menu: menu.clone(),
                updates_shown: std::sync::Mutex::new(0),
            });
            update_tray_updates(app.handle(), updates_count(app.handle()));
            TrayIconBuilder::with_id("flint")
                // macOS tints the monochrome template to match the menu bar;
                // other systems show the icon as is, so use the colour one.
                .icon(if cfg!(target_os = "macos") {
                    tauri::image::Image::from_bytes(include_bytes!("../icons/tray-flint.png"))?
                } else {
                    tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?
                })
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip(preferences::text(&initial.locale, "Flint · 本地服务"))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" | "updates" => show_main(app.clone()),
                    "quit" => quit_app(app.clone()),
                    // Failures show on each service, as in the quick panel.
                    "start_all" | "stop_all" => {
                        let app = app.clone();
                        let method = event.id.as_ref().to_owned();
                        std::thread::spawn(move || {
                            if let Some(core) = app.try_state::<Core>() {
                                let _ = core.handle(serde_json::json!({ "method": method }));
                            }
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_quick_controls(tray.app_handle().clone());
                    }
                })
                .build(app)?;
            updates::schedule(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                // Only the main window controls Dock presence. The menu-bar
                // panel must remain usable without bringing the Dock icon back.
                #[cfg(target_os = "macos")]
                if window.label() == "main" {
                    let _ = window
                        .app_handle()
                        .set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            core,
            host_info,
            save_diagnostics,
            open_issue,
            open_agent_guide,
            get_preferences,
            set_language,
            open_service,
            open_package,
            show_main,
            quit_app,
            toggle_quick_controls,
            set_check_updates,
            set_theme,
            launch_at_login,
            set_launch_at_login,
            install_cli,
            update_status,
            check_for_updates,
            install_update,
            open_release_notes
        ])
        .build(tauri::generate_context!())
        .expect("Flint failed to initialize");
    app.run(move |app, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = event {
            show_main(app.clone());
        }

        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            // A restart after installing an update has already stopped the
            // services, and Tauri does not let it be prevented.
            if code == Some(tauri::RESTART_EXIT_CODE) {
                return;
            }
            if !q.swap(true, Ordering::SeqCst) {
                api.prevent_exit();
                quit_app(app.clone());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::issue_url;

    #[test]
    fn issue_links_pick_the_form_and_encode_the_tool() {
        assert!(issue_url(None, None).ends_with("?template=bug_report.yml"));
        assert_eq!(
            issue_url(Some("tool"), Some(" Kokoro FastAPI & co ")),
            "https://github.com/puzihao2018/Flint/issues/new?template=tool_request.yml&tool=Kokoro%20FastAPI%20%26%20co"
        );
        assert!(issue_url(Some("install"), Some("")).ends_with("template=install_failed.yml"));
        assert!(issue_url(Some("tool"), Some("语音")).ends_with("&tool=%E8%AF%AD%E9%9F%B3"));
    }
}
