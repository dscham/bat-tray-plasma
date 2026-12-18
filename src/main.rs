use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

use bat_tray_plasma::config::{Config, default_config_path};
use bat_tray_plasma::device::visible_devices;
use bat_tray_plasma::notify::{DesktopNotifier, LowBatteryTracker};
use bat_tray_plasma::tray::{TrayAction, TrayManager, apply_config_action};
use bat_tray_plasma::upower;

enum CliCommand {
    Run { config_override: Option<PathBuf> },
    PrintHelp,
    PrintVersion,
}

fn parse_cli_args() -> Result<CliCommand, String> {
    let mut args = std::env::args_os().skip(1);
    let mut config_override = None;

    while let Some(arg) = args.next() {
        let Some(flag) = arg.to_str() else {
            return Err("invalid non-UTF-8 command-line argument".to_owned());
        };
        match flag {
            "-h" | "--help" => return Ok(CliCommand::PrintHelp),
            "-V" | "--version" => return Ok(CliCommand::PrintVersion),
            "-c" | "--config" => {
                let value = args
                    .next()
                    .ok_or_else(|| "missing path after --config".to_owned())?;
                config_override = Some(PathBuf::from(value));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(CliCommand::Run { config_override })
}

fn print_help() {
    println!(
        "{name} {version}\n\
         Minimal UPower D-Bus battery monitor for KDE Plasma and StatusNotifierItem trays.\n\n\
         USAGE:\n    {name} [OPTIONS]\n\n\
         OPTIONS:\n    \
         -c, --config <PATH>    Use a custom config.toml path\n    \
         -h, --help             Show this help message\n    \
         -V, --version          Show version",
        name = env!("CARGO_PKG_NAME"),
        version = env!("CARGO_PKG_VERSION"),
    );
}

fn open_config_in_editor(path: &Path, config: &Config, activation_token: Option<String>) {
    if !path.exists()
        && let Err(err) = config.save_atomic(path)
    {
        eprintln!(
            "bat-tray-plasma: failed to create config before opening {}: {err}",
            path.display()
        );
        return;
    }

    let path_owned = path.to_path_buf();
    std::thread::spawn(move || {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(&path_owned)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(token) = activation_token.filter(|t| !t.is_empty()) {
            cmd.env("XDG_ACTIVATION_TOKEN", token);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                let _ = child.wait();
            }
            Err(err) => {
                eprintln!(
                    "bat-tray-plasma: failed to launch xdg-open for {}: {err}",
                    path_owned.display()
                );
            }
        }
    });
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let config_override = match parse_cli_args() {
        Ok(CliCommand::Run { config_override }) => config_override,
        Ok(CliCommand::PrintHelp) => {
            print_help();
            return;
        }
        Ok(CliCommand::PrintVersion) => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            return;
        }
        Err(msg) => {
            eprintln!("bat-tray-plasma: {msg}");
            std::process::exit(2);
        }
    };

    if let Err(err) = run(config_override).await {
        eprintln!("bat-tray-plasma: fatal error: {err}");
        std::process::exit(1);
    }
}

async fn run(config_override: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    let config_path = match config_override {
        Some(path) => path,
        None => default_config_path()?,
    };

    let mut config = match Config::load_or_create(&config_path) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!(
                "bat-tray-plasma: failed to load {} ({err}); using defaults",
                config_path.display()
            );
            Config::default()
        }
    };

    let (mut devices, mut upower_rx) = upower::start_watcher().await?;
    let (action_tx, mut action_rx) = mpsc::unbounded_channel();
    let mut tray_manager = TrayManager::new(action_tx);
    let mut alert_tracker = LowBatteryTracker::new();
    let mut notifier = DesktopNotifier::new();

    tray_manager.sync(&devices, &config).await;
    let initial_visible = visible_devices(&devices, &config);
    for alert in alert_tracker.evaluate(&initial_visible, &config) {
        notifier.send(&alert).await;
    }

    let mut sighup = signal(SignalKind::hangup())?;
    let mut sigint = signal(SignalKind::interrupt())?;
    let mut sigterm = signal(SignalKind::terminate())?;

    loop {
        tokio::select! {
            Some(updated_devices) = upower_rx.recv() => {
                devices = updated_devices;
                tray_manager.sync(&devices, &config).await;
                let visible = visible_devices(&devices, &config);
                for alert in alert_tracker.evaluate(&visible, &config) {
                    notifier.send(&alert).await;
                }
            }
            Some(action) = action_rx.recv() => {
                match action {
                    TrayAction::Quit => break,
                    TrayAction::OpenConfig { activation_token } => {
                        open_config_in_editor(&config_path, &config, activation_token);
                    }
                    TrayAction::ReloadConfig => {
                        match Config::load_or_create(&config_path) {
                            Ok(reloaded) => {
                                config = reloaded;
                                tray_manager.sync(&devices, &config).await;
                                let visible = visible_devices(&devices, &config);
                                for alert in alert_tracker.evaluate(&visible, &config) {
                                    notifier.send(&alert).await;
                                }
                            }
                            Err(err) => {
                                eprintln!(
                                    "bat-tray-plasma: failed reloading {}: {err}",
                                    config_path.display()
                                );
                            }
                        }
                    }
                    other => {
                        if apply_config_action(&mut config, &other) {
                            if let Err(err) = config.save_atomic(&config_path) {
                                eprintln!(
                                    "bat-tray-plasma: failed saving {}: {err}",
                                    config_path.display()
                                );
                            }
                            tray_manager.sync(&devices, &config).await;
                            let visible = visible_devices(&devices, &config);
                            for alert in alert_tracker.evaluate(&visible, &config) {
                                notifier.send(&alert).await;
                            }
                        }
                    }
                }
            }
            Some(()) = sighup.recv() => {
                match Config::load_or_create(&config_path) {
                    Ok(reloaded) => {
                        config = reloaded;
                        tray_manager.sync(&devices, &config).await;
                        let visible = visible_devices(&devices, &config);
                        for alert in alert_tracker.evaluate(&visible, &config) {
                            notifier.send(&alert).await;
                        }
                    }
                    Err(err) => {
                        eprintln!(
                            "bat-tray-plasma: SIGHUP failed reloading {}: {err}",
                            config_path.display()
                        );
                    }
                }
            }
            Some(()) = sigint.recv() => break,
            Some(()) = sigterm.recv() => break,
            else => break,
        }
    }

    tray_manager.shutdown_all().await;
    Ok(())
}
