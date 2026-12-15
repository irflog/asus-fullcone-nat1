mod config;
mod firewall;
mod ops;
mod router;
mod stun;
mod util;

#[cfg(test)]
mod fake_tests;

use std::path::Path;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "asus-fullcone-nat1 {VERSION} — ASUS router Full Cone (NAT1) plugin\n\
\n\
Full Cone NAT (NAT1) controller (ASUS BE series / Asuswrt-Merlin 3006)\n\
\n\
Usage: asus-fullcone-nat1 <command> [arguments]\n\
\n\
Commands:\n\
  probe             Check the environment and probe the upstream NAT\n\
  doctor            Deep health check (module ABI, daemon, watchdog, network, rules)\n\
  enable            Enable Full Cone NAT\n\
  disable           Disable Full Cone NAT (and clean up existing UDP mappings in scope)\n\
  status [--json]   Show current status\n\
  diagnose [--json] Show diagnostic information\n\
  diag [file]       Export a diagnostic bundle (prints to stdout if no file given)\n\
  reapply           Reapply firewall rules\n\
  recover           Clean up residual rules (reapplies automatically if enabled)\n\
  stun              Re-probe the upstream NAT type\n\
  scope             Set scope: asus-fullcone-nat1 scope <all|whitelist|blacklist> [devices...]\n\
  config export [file]  Export configuration JSON\n\
  config import <file>  Import configuration JSON and apply it\n\
  config reset          Reset configuration to defaults (disable and clean up rules)\n\
  menu <wan|firewall|tools|addons>  Set the admin page menu location\n\
  wake              Boot entry point (restore rules and start the rule monitor)\n\
  watchdog          Scheduled watchdog entry (check rules, monitor, menu and cron)\n\
  monitor           Run the rule monitor in the foreground (auto-maintain rules)\n\
  install           Install to /jffs/fullcone and configure boot persistence\n\
  uninstall         Remove the program, rules and boot persistence\n\
  version           Show version\n\
  help              Show this help"
    );
}

fn print_lines(title: &str, text: &str) {
    println!("{}\n{}", title, "━".repeat(40));
    for line in text.lines() {
        println!("  {}", line);
    }
}

fn print_status(diagnose: bool) {
    let title = if diagnose {
        "Full Cone NAT (NAT1) Diagnosis"
    } else {
        "Full Cone NAT (NAT1) Status"
    };
    print_lines(title, &ops::status_text(diagnose));
}

fn cmd_probe() -> Result<(), String> {
    let (_, text) = ops::run_probe();
    print_lines("Full Cone NAT (NAT1) Health Check", &text);
    Ok(())
}

fn cmd_doctor() -> Result<(), String> {
    let (ok, text) = ops::run_doctor();
    print_lines("Full Cone NAT (NAT1) Deep Health Check", &text);
    if ok {
        Ok(())
    } else {
        Err(String::new())
    }
}

fn cmd_config(args: &[String]) -> Result<(), String> {
    match args.first().map(|s| s.as_str()).unwrap_or("") {
        "export" => {
            let path = args.get(1).map(|s| Path::new(s.as_str()));
            let text = ops::export_config(path)?;
            if let Some(path) = path {
                println!("✓ Configuration exported to {}", path.display());
            } else {
                println!("{}", text);
            }
            Ok(())
        }
        "import" => {
            let path = args
                .get(1)
                .map(|s| Path::new(s.as_str()))
                .ok_or_else(|| "Usage: asus-fullcone-nat1 config import <file>".to_string())?;
            ops::import_config(path)?;
            println!("✓ Configuration imported");
            print_status(false);
            Ok(())
        }
        "reset" => {
            ops::reset_config()?;
            println!("✓ Configuration reset to defaults; rules cleaned up");
            Ok(())
        }
        other => Err(format!(
            "Usage: asus-fullcone-nat1 config <export [file]|import <file>|reset>\nUnknown subcommand: {}",
            other
        )),
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    match cmd {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("asus-fullcone-nat1 {}", VERSION);
            Ok(())
        }
        "probe" => cmd_probe(),
        "doctor" => cmd_doctor(),
        "status" => {
            if args.iter().skip(1).any(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::to_string(&ops::webui_json()).map_err(|e| e.to_string())?
                );
            } else {
                print_status(false);
            }
            Ok(())
        }
        "diagnose" => {
            if args.iter().skip(1).any(|a| a == "--json") {
                println!(
                    "{}",
                    serde_json::to_string(&ops::webui_json()).map_err(|e| e.to_string())?
                );
            } else {
                print_status(true);
            }
            Ok(())
        }
        "diag" | "export-diag" => {
            let path = args.get(1).map(|s| Path::new(s.as_str()));
            let result = ops::write_diagnostic_bundle(path)?;
            println!("{}", result);
            Ok(())
        }
        "enable" => {
            let _ = ops::enable()?;
            println!("✓ Full Cone NAT enabled");
            print_status(false);
            Ok(())
        }
        "disable" => {
            let _ = ops::disable()?;
            println!("✓ Full Cone NAT disabled");
            print_status(false);
            Ok(())
        }
        "reapply" => {
            let _ = ops::reapply()?;
            println!("✓ Rules reapplied");
            print_status(false);
            Ok(())
        }
        "recover" => {
            let _ = ops::recover()?;
            println!("✓ Residual rules cleaned");
            print_status(false);
            Ok(())
        }
        "stun" => {
            let _ = ops::refresh_stun()?;
            print_status(false);
            Ok(())
        }
        "scope" => {
            let mode_s = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let mode = config::ScopeMode::parse(mode_s).ok_or_else(|| {
                "Usage: asus-fullcone-nat1 scope <all|whitelist|blacklist> [device IP/MAC...]"
                    .to_string()
            })?;
            ops::set_scope(mode, &args[2..])?;
            println!("✓ Scope updated");
            print_status(false);
            Ok(())
        }
        "config" => cmd_config(&args[1..]),
        "menu" => {
            let loc = args.get(1).map(|s| s.as_str()).unwrap_or("");
            println!("{}", ops::set_menu_location(loc)?);
            Ok(())
        }
        "status-json" => {
            let v = ops::webui_json();
            println!("{}", serde_json::to_string(&v).map_err(|e| e.to_string())?);
            Ok(())
        }
        "config-value" => {
            let key = args.get(1).map(|s| s.as_str()).unwrap_or("");
            println!("{}", ops::config_value(key));
            Ok(())
        }
        "ui-action" => {
            let action = args.get(1).map(|s| s.as_str()).unwrap_or("save");
            let enabled = args.get(2).map(|s| s.as_str()).unwrap_or("0");
            let mode = args.get(3).map(|s| s.as_str()).unwrap_or("all");
            let devices = args.get(4).map(|s| s.as_str()).unwrap_or("");
            let interval = args.get(5).map(|s| s.as_str()).unwrap_or("");
            let stun = args.get(6).map(|s| s.as_str()).unwrap_or("");
            let extra = args.get(7).map(|s| s.as_str()).unwrap_or("");
            ops::ui_action(action, enabled, mode, devices, interval, stun, extra)?;
            Ok(())
        }
        "wake" => {
            ops::wake();
            Ok(())
        }
        "watchdog" => {
            ops::watchdog();
            Ok(())
        }
        "monitor" => ops::run_monitor(),
        "install" => {
            if !router::is_root() {
                return Err(
                    "Installation requires root; run it from the router's admin SSH terminal".into(),
                );
            }
            println!("{}", ops::install()?);
            Ok(())
        }
        "uninstall" => {
            if !router::is_root() {
                return Err(
                    "Uninstallation requires root; run it from the router's admin SSH terminal"
                        .into(),
                );
            }
            println!("{}", ops::uninstall()?);
            Ok(())
        }
        other => Err(format!(
            "Available commands: probe, doctor, enable, disable, status, diagnose, diag, reapply, recover, stun, scope, config, menu, wake, watchdog, monitor, install, uninstall, version, help\nUnknown command: {}",
            other
        )),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{}", e);
            }
            ExitCode::FAILURE
        }
    }
}
