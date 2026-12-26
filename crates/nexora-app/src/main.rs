//! NEXORA desktop application.

#![windows_subsystem = "windows"]

use std::sync::Arc;

use futures::StreamExt;
use nexora_app::links::{self, Order};
use nexora_app::{logging, shell, startup};
use nexora_i18n::{Catalog, Lang, Msg, msg};
use nexora_platform::env::{DEV_BUILD, Environment};
use nexora_platform::instance::{Acquired, SingleInstance};
use nexora_platform::paths::{AppPaths, ENV_DATA_DIR};

fn main() {
    startup::mark_started();
    // A restart (to restore a backup) waits for the instance it replaces.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    startup::wait_for_previous_instance(&args);
    let order = Order::of(&args);
    if order == Order::Erase {
        std::process::exit(startup::erase());
    }
    let paths = app_paths();
    // Left before the running instance wakes up; a first one reads it too.
    if let Some((_, paths)) = &paths {
        match order {
            Order::Open(route) => links::leave(&paths.data, route),
            Order::File(file) => links::leave_file(&paths.data, &file),
            Order::Start | Order::Erase => {}
        }
    }
    // A second start shows the running window and ends.
    let instance = match SingleInstance::acquire(&startup::app_id()) {
        Ok(Acquired::First(instance)) => Some(instance),
        Ok(Acquired::AlreadyRunning) => return,
        // Without the lock the application still works.
        Err(_) => None,
    };
    let Some((env, paths)) = paths else {
        std::process::exit(1)
    };
    run(&env, paths, instance);
}

/// The environment and the folders of this run.
fn app_paths() -> Option<(Environment, AppPaths)> {
    let env = Environment::load(&std::env::current_dir().unwrap_or_default()).unwrap_or_default();
    // A development build never uses the folders of the installed one.
    let dev_dir = std::env::var("LOCALAPPDATA")
        .map(|d| {
            std::path::Path::new(&d)
                .join(startup::DEV_DIR_NAME)
                .display()
                .to_string()
        })
        .ok()
        .filter(|_| DEV_BUILD);
    let paths = AppPaths::resolve(|key| {
        env.get(key).or_else(|| {
            let beside = || startup::own_dir().map(|d| d.display().to_string());
            (key == ENV_DATA_DIR)
                .then(|| beside().or_else(|| dev_dir.clone()))
                .flatten()
        })
    })
    .ok()?;
    Some((env, paths))
}

fn run(env: &Environment, paths: AppPaths, instance: Option<SingleInstance>) {
    let _ = std::fs::create_dir_all(&paths.logs);
    let (_log_guard, log_level) = match logging::subscriber(&paths.logs, DEV_BUILD, |key| env.get(key)) {
        Ok((subscriber, level)) => (
            tracing::subscriber::set_global_default(subscriber).ok(),
            Some(level),
        ),
        Err(_) => (None, None),
    };
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");
    let data = paths.data.clone();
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
    if let Some(level) = &log_level {
        logging::follow_setting(level, &settings, &bus);
    }
    let shared = Arc::new(services.clone());
    gpui_platform::application()
        .with_assets(nexora_widgets::Assets)
        .run(move |cx| {
            nexora_ui::fonts::load(cx);
            if startup::times_are_still() {
                nexora_ui::i18n::keep_times_still();
            }
            nexora_ui::i18n::set_language(shell::language_from(&settings), cx);
            nexora_ui::state::BusBridge::install(&bus, cx);
            cx.set_global(shell::AppShortcuts::default());
            cx.set_global(nexora_ui::window::CloseGuard::default());
            shared.start_background();
            shell::open(shared, files, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                while activate_rx.next().await.is_some() {
                    let (route, files) = (links::take(&data), links::take_files(&data));
                    cx.update(|cx| shell::activate_main(route, files, cx));
                }
            })
            .detach();
        });
    services.stop_background();
    drop(services);
    drop(instance);
}
