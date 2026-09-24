#![windows_subsystem = "windows"]

mod codex_quota;
mod demo;
mod demo_motion;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod diagnose;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod localization;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod models;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod native_interop;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod poller;
mod production;
mod task_events;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod theme;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod tray_icon;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod updater;
#[allow(dead_code)] // Legacy APIs remain available for existing regression tests.
mod window;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let diagnose_enabled = args.iter().any(|arg| arg == "--diagnose");
    if diagnose_enabled {
        match diagnose::init() {
            Ok(path) => {
                diagnose::log(format!("startup args={args:?} log_path={}", path.display()));
                diagnose::log(format!(
                    "version={} install_channel={:?} executable={}",
                    env!("CARGO_PKG_VERSION"),
                    updater::current_install_channel(),
                    std::env::current_exe()
                        .map(|value| value.display().to_string())
                        .unwrap_or_else(|error| format!("unavailable:{error}"))
                ));
            }
            Err(error) => {
                // Logging may not be available yet, but keep startup behavior unchanged.
                let _ = error;
            }
        }
    }

    if let Some(exit_code) = updater::handle_cli_mode(&args) {
        if diagnose_enabled {
            diagnose::log(format!("cli mode exited with code {exit_code}"));
        }
        std::process::exit(exit_code);
    }

    if diagnose_enabled {
        diagnose::log(if args.iter().any(|arg| arg == "--demo") {
            "entering demo::run"
        } else {
            "entering shared native presentation (real sources)"
        });
    }
    demo::run(&args);
}
