//! NEXORA desktop application.

#![windows_subsystem = "windows"]

use std::sync::Arc;

use futures::StreamExt;
use gpui::AppContext;
use nexora_app::{logging, shell, startup};
use nexora_i18n::{Catalog, Lang, Msg, msg};
use nexora_platform::env::{DEV_BUILD, Environment};
use nexora_platform::instance::{Acquired, SingleInstance};
use nexora_platform::paths::AppPaths;

fn main() {
    // A restart (to restore a backup) waits for the instance it replaces.
    startup::wait_for_previous_instance(&std::env::args().collect::<Vec<_>>());
    // A second start shows the running window and ends.
    let instance = match SingleInstance::acquire(startup::APP_ID) {
        Ok(Acquired::First(instance)) => Some(instance),
        Ok(Acquired::AlreadyRunning) => return,
        // Without the lock the application still works.
        Err(_) => None,
    };
    let env = Environment::load(&std::env::current_dir().unwrap_or_default()).unwrap_or_default();
    let Ok(paths) = AppPaths::resolve(|key| env.get(key)) else {
        std::process::exit(1)
    };
    let _ = std::fs::create_dir_all(&paths.logs);
    let _log_guard = match logging::subscriber(&paths.logs, DEV_BUILD, |key| env.get(key)) {
        Ok((subscriber, _level)) => tracing::subscriber::set_global_default(subscriber).ok(),
        Err(_) => None,
    };
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    let files = shell::ShellFiles {
        window: paths.window_state_file(),
        layout: paths.layout_file(),
    };
    let services = match startup::start(paths) {
        Ok(services) => services,
        Err(e) => {
            tracing::error!(error = %e, "startup failed");
            // No settings without a database: the language of Windows.
            let catalog = Catalog::new(Lang::from_locale(&nexora_platform::locale::user_locale()));
            nexora_platform::shell::error_box(
                &catalog.format(&msg!("common-startup-failed")),
                &catalog.format(&Msg::error(&e)),
            );
            std::process::exit(1);
        }
    };
    let (activate_tx, mut activate_rx) = futures::channel::mpsc::unbounded::<()>();
    if let Some(instance) = &instance {
        instance.on_activation(move || {
            let _ = activate_tx.unbounded_send(());
        });
    }
    let settings = Arc::clone(&services.settings);
    let bus = services.bus.clone();
    let shared = Arc::new(services.clone());
    gpui_platform::application()
        .with_assets(nexora_widgets::Assets)
        .run(move |cx| {
            nexora_ui::fonts::load(cx);
            nexora_ui::i18n::set_language(shell::language_from(&settings), cx);
            nexora_ui::state::BusBridge::install(&bus, cx);
            cx.set_global(shell::AppShortcuts::default());
            cx.set_global(nexora_ui::window::CloseGuard::default());
            let daily = shared.clone();
            cx.background_spawn(async move { daily.daily_backup() }).detach();
            shell::open(shared, files, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                while activate_rx.next().await.is_some() {
                    cx.update(|cx| {
                        if let Some(window) = cx.windows().first() {
                            let _ = window.update(cx, |_, window, _| window.activate_window());
                        }
                    });
                }
            })
            .detach();
        });
    drop(services);
    drop(instance);
}
