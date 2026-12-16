#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use flint_core::{
    api::Request,
    engine::{Engine, View},
    host,
    message::Message,
    msg,
};
mod preferences;
mod updates;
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
    if let Some(engine) = app.try_state::<Engine>() {
        let count = engine.updates().len();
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
#[tauri::command]
async fn core(engine: State<'_, Engine>, request: Request) -> Result<serde_json::Value, Message> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.handle(request))
        .await
        .map_err(Message::raw)?
}
#[tauri::command]
fn open_service(engine: State<Engine>, id: String, target: String) -> Result<(), Message> {
    let v: View = engine.view(&id)?;
    match target.as_str() {
        "endpoint" => {
            if v.status != "running" {
                return Err(msg!("desktop.service_not_ready"));
            }
            open::that(&v.endpoint).map_err(Message::raw)
        }
        "docs" => {
            open::that(format!("http://127.0.0.1:{}/docs", v.config.port)).map_err(Message::raw)
        }
        "source" => open_package(v.config.recipe),
        // A page the package lists under `usage.open`, e.g. "open:0".
        page if page.starts_with("open:") => {
            if v.status != "running" {
                return Err(msg!("desktop.service_not_ready"));
            }
            let url = page[5..]
                .parse::<usize>()
                .ok()
                .and_then(|n| {
                    v.usage.as_ref()?["open"][n]["url"]
                        .as_str()
                        .map(str::to_owned)
                })
                .filter(|u| u.starts_with("http://127.0.0.1:"))
                .ok_or_else(|| msg!("desktop.link_unsupported"))?;
            open::that(url).map_err(Message::raw)
        }
        "logs" => open::that(engine.log_path(&id)?).map_err(Message::raw),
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
        // No engine when another host owned the data folder at startup.
        if let Some(engine) = app.try_state::<Engine>() {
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
        .manage(Updates::default())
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
            // second copy of the app; this covers `flint serve`.
            let lock = match host::lock(&root) {
                Ok(lock) => lock,
                Err(busy) => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.hide();
                    }
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(busy.render(&initial.locale))
                        .title("Flint")
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
            };
            app.manage(store);
            let engine = Engine::new(root.clone(), uv).map_err(std::io::Error::other)?;
            forward_events(app.handle().clone(), &engine);
            // The CLI and agents reach this engine through the local socket.
            if let Err(e) = host::serve(engine.clone(), &root, &lock, "desktop") {
                eprintln!("Flint: the local socket is unavailable: {e}");
            }
            app.manage(lock);
            // Services marked "start with Flint"; the engine reports any that
            // cannot start on the service itself.
            let autostart = engine.clone();
            engine.start_catalog_updates();
            std::thread::spawn(move || {
                // Patch updates the user allowed come first, so services
                // start on the new version.
                autostart.apply_auto_updates();
                autostart.start_auto_services();
            });
            app.manage(engine);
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
            if let Some(engine) = app.try_state::<Engine>() {
                update_tray_updates(app.handle(), engine.updates().len());
            }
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
                    "start_all" => {
                        if let Some(engine) = app.try_state::<Engine>() {
                            let engine = engine.inner().clone();
                            std::thread::spawn(move || engine.start_all());
                        }
                    }
                    "stop_all" => {
                        if let Some(engine) = app.try_state::<Engine>() {
                            engine.stop_all();
                        }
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
