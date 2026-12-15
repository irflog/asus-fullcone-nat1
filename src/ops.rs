use serde_json::{json, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::{Config, ScopeMode, MENU_LOCATIONS};
use crate::firewall;
use crate::router;
use crate::stun;
use crate::util;

const UI_ASP: &str = include_str!("../router-ui/asus-fullcone-nat1.asp");
const UI_WEBUI: &str = include_str!("../router-ui/asus-fullcone-nat1-webui");
const UI_SERVICE: &str = include_str!("../router-ui/asus-fullcone-nat1-service");

fn ui_script(name: &str) -> PathBuf {
    util::state_dir().join(name)
}

fn run_webui_script(arg: &str) {
    let script = ui_script("asus-fullcone-nat1-webui");
    if script.exists() {
        let _ = Command::new(&script)
            .arg(arg)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn webui_dir() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_WEBUI_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/www/user"))
}

pub fn write_webui_status() {
    let dir = webui_dir();
    if !dir.is_dir() {
        return;
    }
    let val = webui_json();
    if let Ok(data) = serde_json::to_vec(&val) {
        let path = dir.join("asus_fullcone_nat1_status.json");
        if fs::read(&path).map(|old| old == data).unwrap_or(false) {
            return;
        }
        let _ = util::write_atomic(&path, &data, Some(0o644));
    }
}

pub fn webui_json() -> Value {
    status_json()
}

fn record_pending_action(action: &str) {
    let v = json!({
        "action": action,
        "ok": false,
        "pending": true,
        "message": "执行中",
        "message_en": "Running",
        "time": util::now_unix(),
    });
    if let Ok(data) = serde_json::to_vec(&v) {
        let _ = util::write_atomic(&util::last_action_path(), &data, Some(0o644));
    }
}

fn record_action(action: &str, ok: bool, message: &str) {
    let now = util::now_unix();
    let v = json!({
        "action": action,
        "ok": ok,
        "pending": false,
        "message": message,
        "message_en": message,
        "time": now,
    });
    if let Ok(data) = serde_json::to_vec(&v) {
        let _ = util::write_atomic(&util::last_action_path(), &data, Some(0o644));
    }
    let line = format!(
        "{} {} {}",
        now,
        action,
        if ok {
            format!("OK {}", message)
        } else {
            format!("FAIL {}", message)
        }
    );
    util::append_rotating_line(&util::actions_log_path(), &line, 64 * 1024);
}

fn recent_actions(limit: usize) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(util::actions_log_path()) else {
        return Vec::new();
    };
    let mut out: Vec<Value> = Vec::new();
    for line in text.lines().rev() {
        if out.len() >= limit {
            break;
        }
        let mut parts = line.splitn(4, ' ');
        let Some(ts) = parts.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        let Some(action) = parts.next() else {
            continue;
        };
        let Some(status) = parts.next() else {
            continue;
        };
        let message = parts.next().unwrap_or("");
        let ok = status == "OK";
        out.push(json!({
            "time": ts,
            "action": action,
            "ok": ok,
            "message": message,
            "message_en": message,
        }));
    }
    out
}

pub fn last_action_json() -> Value {
    util::read_to_string_trim(&util::last_action_path())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null)
}

fn write_monitor_heartbeat() {
    let _ = util::ensure_dir(&util::runtime_dir());
    let _ = fs::write(
        util::monitor_heartbeat_path(),
        format!("{}\n", util::now_unix()),
    );
}

pub fn read_monitor_heartbeat() -> Option<u64> {
    util::read_to_string_trim(&util::monitor_heartbeat_path()).and_then(|s| s.parse::<u64>().ok())
}

fn cru_program() -> Option<String> {
    util::find_program(
        "cru",
        &["/usr/sbin/cru", "/sbin/cru", "/usr/bin/cru", "/bin/cru"],
    )
}

pub fn watchdog_cron_installed() -> bool {
    let Some(cru) = cru_program() else {
        return false;
    };
    util::run_capture(&cru, &["l"])
        .ok()
        .map(|o| o.success && o.stdout.contains("asus_fullcone_nat1_watchdog"))
        .unwrap_or(false)
}

fn ensure_watchdog_cron() {
    let Some(cru) = cru_program() else {
        return;
    };
    let _ = util::run_capture(&cru, &["d", "nat1_watchdog"]);
    let bin = util::bin_path();
    if !bin.exists() || watchdog_cron_installed() {
        return;
    }
    let _ = util::run_capture(&cru, &["d", "asus_fullcone_nat1_watchdog"]);
    let spec = format!("*/5 * * * * {} watchdog >/dev/null 2>&1", bin.display());
    let _ = util::run_capture(&cru, &["a", "asus_fullcone_nat1_watchdog", spec.as_str()]);
}

fn remove_watchdog_cron() {
    if let Some(cru) = cru_program() {
        let _ = util::run_capture(&cru, &["d", "asus_fullcone_nat1_watchdog"]);
        let _ = util::run_capture(&cru, &["d", "nat1_watchdog"]);
    }
}

fn preflight_enable() -> Result<(router::DeviceInfo, router::WanInfo, router::LanInfo), String> {
    if let Err(e) = firewall::ensure_module_loaded() {
        util::write_rule_error(&e);
        return Err(e);
    }
    let dev = router::detect_device();
    if !dev.supported {
        return Err(
            "This firmware lacks the ASUS_FULLCONE_NAT1 kernel acceleration component; install the matching xt_ASUS_FULLCONE_NAT1 module and iptables extension"
                .to_string(),
        );
    }
    let (wan, lan) = router::validate_topology()?;
    if firewall::has_foreign_fullcone().unwrap_or(false) {
        return Err(
            "Conflicting Full Cone / acceleration rules detected; disable other plugins first"
                .to_string(),
        );
    }
    Ok((dev, wan, lan))
}

pub fn allowed_cidrs(cfg: &Config, lan: &router::LanInfo) -> Vec<String> {
    let mut cidrs = vec![lan.cidr.clone()];
    for extra in &cfg.extra_cidrs {
        if !cidrs.contains(extra) {
            cidrs.push(extra.clone());
        }
    }
    cidrs
}

fn resolved_ips_for(cfg: &Config, lan: &router::LanInfo) -> Vec<String> {
    if cfg.scope.mode == ScopeMode::All {
        return Vec::new();
    }
    let clients = router::clients_for(Some(lan), &cfg.extra_cidrs);
    let cidrs = allowed_cidrs(cfg, lan);
    router::resolve_scope(&cfg.scope.devices, &clients, &cidrs, &lan.ip).ips
}

fn flush_cfg_conntrack(cfg: &Config, lan: &router::LanInfo) -> usize {
    let resolved = resolved_ips_for(cfg, lan);
    let cidrs = allowed_cidrs(cfg, lan);
    firewall::flush_conntrack_scope(&cidrs, &lan.ip, cfg.scope.mode, &resolved)
}

fn apply_config(cfg: &Config) -> Result<bool, String> {
    if !cfg.enabled {
        let had_residual = firewall::has_residual();
        if had_residual {
            firewall::cleanup()?;
        }
        let had_sig = fs::remove_file(util::applied_sig_path()).is_ok();
        return Ok(had_residual || had_sig);
    }
    let (_dev, wan, lan) = preflight_enable()?;
    let resolved_ips = resolved_ips_for(cfg, &lan);
    let cidrs = allowed_cidrs(cfg, &lan);
    let sig = format!(
        "{}|{}|{}|{}|{}",
        wan.iface,
        cidrs.join(","),
        lan.ip,
        cfg.scope.mode.as_str(),
        resolved_ips.join(",")
    );
    if firewall::is_applied()
        && util::read_to_string_trim(&util::applied_sig_path()).as_deref() == Some(sig.as_str())
    {
        return Ok(false);
    }
    firewall::apply(&wan.iface, &cidrs, &lan.ip, cfg.scope.mode, &resolved_ips)?;
    let _ = util::write_atomic(&util::applied_sig_path(), sig.as_bytes(), Some(0o644));
    Ok(true)
}

pub fn reconcile(cfg: &Config) -> Result<(), String> {
    let res = apply_config(cfg);
    match &res {
        Ok(_) => util::write_rule_error(""),
        Err(e) => util::write_rule_error(e),
    }
    write_webui_status();
    res.map(|_| ())
}

fn with_config_lock<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String>,
{
    let _lock = util::FileLock::acquire(&util::config_lock_path(), Duration::from_secs(10))?;
    f()
}

pub fn enable() -> Result<Value, String> {
    with_config_lock(enable_locked)
}

fn enable_locked() -> Result<Value, String> {
    let mut cfg = Config::load();
    if !cfg.enabled {
        preflight_enable()?;
        cfg.enabled = true;
        cfg.save()?;
    }
    reconcile(&cfg)?;
    Ok(status_json())
}

pub fn disable() -> Result<Value, String> {
    with_config_lock(disable_locked)
}

fn disable_locked() -> Result<Value, String> {
    let mut cfg = Config::load();
    if let Ok(lan) = router::lan_info() {
        let _ = flush_cfg_conntrack(&cfg, &lan);
    }
    cfg.enabled = false;
    cfg.save()?;
    if let Err(e) = firewall::cleanup() {
        util::write_rule_error(&e);
        return Err(e);
    }
    let _ = fs::remove_file(util::applied_sig_path());
    util::write_rule_error("");
    write_webui_status();
    Ok(status_json())
}

pub fn reapply() -> Result<Value, String> {
    let cfg = Config::load();
    if !cfg.enabled {
        return Err("Full Cone NAT is not enabled; turn it on first".to_string());
    }
    reconcile(&cfg)?;
    Ok(status_json())
}

pub fn recover() -> Result<Value, String> {
    let cfg = Config::load();
    firewall::cleanup()?;
    let _ = fs::remove_file(util::applied_sig_path());
    util::write_rule_error("");
    if cfg.enabled {
        reconcile(&cfg)?;
    }
    write_webui_status();
    Ok(status_json())
}

pub fn normalize_device_list(devices: &[String]) -> Result<Vec<String>, String> {
    let mut norm: Vec<String> = Vec::new();
    for raw in devices {
        for tok in raw.split(|c: char| c == ',' || c.is_whitespace()) {
            let v = tok.trim().to_ascii_lowercase();
            if v.is_empty() {
                continue;
            }
            let is_ip = util::parse_ipv4(&v).is_some();
            let is_mac = util::normalize_mac(&v).is_some();
            if !is_ip && !is_mac {
                return Err(format!(
                    "Invalid device address: {} (only IPv4 or MAC addresses are supported)",
                    tok
                ));
            }
            let v = if is_mac {
                util::normalize_mac(&v).unwrap_or(v)
            } else {
                v
            };
            if !norm.contains(&v) {
                norm.push(v);
            }
            if norm.len() > 256 {
                return Err("Too many devices (max 256)".to_string());
            }
        }
    }
    Ok(norm)
}

fn normalize_extra_cidrs(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for tok in raw.split(|c: char| c == ',' || c.is_whitespace()) {
        let tok = tok.trim();
        if tok.is_empty() {
            continue;
        }
        let Some((net, prefix)) = util::parse_cidr(tok) else {
            return Err(format!(
                "Invalid LAN subnet: {} (example: 192.168.2.0/24)",
                tok
            ));
        };
        if !(8..=32).contains(&prefix) || !util::is_private_ipv4(net) || util::is_cgnat_ipv4(net) {
            return Err(format!(
                "Invalid LAN subnet: {} (only private IPv4 subnets with prefix 8-32 are supported)",
                tok
            ));
        }
        let cidr = format!("{}/{}", util::ipv4_to_string(net), prefix);
        if !out.contains(&cidr) {
            out.push(cidr);
        }
        if out.len() > 8 {
            return Err("At most 8 extra LAN subnets are allowed".to_string());
        }
    }
    Ok(out)
}

pub fn set_scope(mode: ScopeMode, devices: &[String]) -> Result<(), String> {
    with_config_lock(|| set_scope_locked(mode, devices))
}

fn set_scope_locked(mode: ScopeMode, devices: &[String]) -> Result<(), String> {
    let mut cfg = Config::load();
    let old = cfg.clone();
    let norm = normalize_device_list(devices)?;
    cfg.scope.mode = mode;
    cfg.scope.devices = norm;
    if old.enabled {
        if let Ok(lan) = router::lan_info() {
            if old.scope.mode != cfg.scope.mode || old.scope.devices != cfg.scope.devices {
                let _ = flush_cfg_conntrack(&old, &lan);
            }
        }
        cfg.save()?;
        reconcile(&cfg)?;
    } else {
        cfg.save()?;
    }
    write_webui_status();
    Ok(())
}

pub fn refresh_stun() -> Result<Value, String> {
    let cfg = Config::load();
    let wan = router::wan_info().ok();
    let wan_ip = wan.map(|w| w.ip).unwrap_or_default();
    let result = stun::detect(&cfg.stun_servers, &wan_ip);
    stun::save_cached(&result);
    let status = status_json();
    write_webui_status();
    Ok(status)
}

fn is_on(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "on" | "true" | "yes" | "enabled"
    )
}

fn ui_save(
    enabled_value: &str,
    mode_value: &str,
    devices_value: &str,
    interval_value: &str,
    stun_value: &str,
    extra_cidrs_value: &str,
) -> Result<Value, String> {
    with_config_lock(|| {
        ui_save_locked(
            enabled_value,
            mode_value,
            devices_value,
            interval_value,
            stun_value,
            extra_cidrs_value,
        )
    })
}

fn ui_save_locked(
    enabled_value: &str,
    mode_value: &str,
    devices_value: &str,
    interval_value: &str,
    stun_value: &str,
    extra_cidrs_value: &str,
) -> Result<Value, String> {
    let enabled = is_on(enabled_value);
    let mode = ScopeMode::parse(mode_value.trim().to_ascii_lowercase().as_str())
        .ok_or_else(|| format!("Invalid scope mode: {}", mode_value))?;
    let raw_devices = if devices_value.trim().is_empty() {
        Vec::new()
    } else {
        vec![devices_value.to_string()]
    };
    let devices = normalize_device_list(&raw_devices)?;
    let extra_cidrs = normalize_extra_cidrs(extra_cidrs_value)?;

    let old = Config::load();
    let mut cfg = old.clone();
    cfg.enabled = enabled;
    cfg.scope.mode = mode;
    cfg.scope.devices = devices;
    cfg.extra_cidrs = extra_cidrs;
    if !interval_value.trim().is_empty() {
        let secs: u64 = interval_value
            .trim()
            .parse()
            .map_err(|_| format!("Invalid interval: {}", interval_value))?;
        if !(2..=3600).contains(&secs) {
            return Err("Interval must be between 2 and 3600 seconds".to_string());
        }
        cfg.reconcile_interval_secs = secs;
    }
    if !stun_value.trim().is_empty() {
        let mut servers: Vec<String> = Vec::new();
        for tok in stun_value.split(|c: char| c == ',' || c.is_whitespace()) {
            let tok = tok.trim();
            if tok.is_empty() {
                continue;
            }
            if !servers.contains(&tok.to_string()) {
                servers.push(tok.to_string());
            }
        }
        cfg.stun_servers = servers;
    }
    let cfg = cfg.sanitize();

    if enabled {
        preflight_enable()?;
    }
    if let Ok(lan) = router::lan_info() {
        if old.enabled
            && (!enabled
                || old.scope.mode != cfg.scope.mode
                || old.scope.devices != cfg.scope.devices
                || old.extra_cidrs != cfg.extra_cidrs)
        {
            let _ = flush_cfg_conntrack(&old, &lan);
        }
    }
    cfg.save()?;
    if cfg.enabled {
        reconcile(&cfg)?;
    } else {
        firewall::cleanup()?;
        let _ = fs::remove_file(util::applied_sig_path());
        util::write_rule_error("");
    }
    write_webui_status();
    Ok(status_json())
}

pub fn ui_action(
    action: &str,
    enabled_value: &str,
    mode_value: &str,
    devices_value: &str,
    interval_value: &str,
    stun_value: &str,
    extra_cidrs_value: &str,
) -> Result<Value, String> {
    let action = if action.trim().is_empty() {
        "save"
    } else {
        action.trim()
    };
    record_pending_action(action);
    write_webui_status();
    let res = match action {
        "save" => ui_save(
            enabled_value,
            mode_value,
            devices_value,
            interval_value,
            stun_value,
            extra_cidrs_value,
        ),
        "reapply" => reapply(),
        "recover" => recover(),
        "stun" => refresh_stun(),
        "enable" => enable(),
        "disable" => disable(),
        other => Err(format!("Unknown action: {}", other)),
    };
    match &res {
        Ok(_) => record_action(
            action,
            true,
            match action {
                "save" => "Saved and applied",
                "reapply" => "Rules reapplied",
                "recover" => "Residual rules cleaned",
                "stun" => "Upstream NAT rechecked",
                "enable" => "Full Cone NAT enabled",
                "disable" => "Full Cone NAT disabled",
                _ => "Done",
            },
        ),
        Err(e) => record_action(action, false, e),
    }
    run_webui_script("refresh");
    write_webui_status();
    match res {
        Ok(_) => Ok(status_json()),
        Err(e) => Err(e),
    }
}

pub fn set_menu_location(location: &str) -> Result<String, String> {
    with_config_lock(|| set_menu_location_locked(location))
}

fn set_menu_location_locked(location: &str) -> Result<String, String> {
    let location = location.trim().to_ascii_lowercase();
    if !MENU_LOCATIONS.contains(&location.as_str()) {
        return Err(format!(
            "Invalid menu location: {} (choices: {})",
            location,
            MENU_LOCATIONS.join(" / ")
        ));
    }
    let mut cfg = Config::load();
    cfg.menu_location = location.clone();
    cfg.save()?;
    run_webui_script("mount");
    write_webui_status();
    Ok(format!("Admin page menu location set to {}", location))
}

pub fn config_value(key: &str) -> String {
    let cfg = Config::load();
    match key {
        "menu_location" => cfg.menu_location,
        "reconcile_interval_secs" => cfg.reconcile_interval_secs.to_string(),
        _ => String::new(),
    }
}

pub fn export_config(path: Option<&Path>) -> Result<String, String> {
    let cfg = Config::load();
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    if let Some(path) = path {
        util::write_atomic(path, text.as_bytes(), Some(0o600))?;
    }
    Ok(text)
}

pub fn import_config(path: &Path) -> Result<Value, String> {
    with_config_lock(|| import_config_locked(path))
}

fn import_config_locked(path: &Path) -> Result<Value, String> {
    let data = fs::read(path)
        .map_err(|e| format!("Failed to read config file {}: {}", path.display(), e))?;
    let cfg: Config =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid config file: {}", e))?;
    let cfg = cfg.sanitize();
    if cfg.enabled {
        preflight_enable()?;
    }
    let old = Config::load();
    if let Ok(lan) = router::lan_info() {
        if old.enabled {
            let _ = flush_cfg_conntrack(&old, &lan);
        }
    }
    cfg.save()?;
    if cfg.enabled {
        reconcile(&cfg)?;
    } else {
        firewall::cleanup()?;
        let _ = fs::remove_file(util::applied_sig_path());
        util::write_rule_error("");
    }
    record_action("import", true, "Configuration imported");
    write_webui_status();
    Ok(status_json())
}

pub fn reset_config() -> Result<Value, String> {
    with_config_lock(reset_config_locked)
}

fn reset_config_locked() -> Result<Value, String> {
    let old = Config::load();
    if let Ok(lan) = router::lan_info() {
        if old.enabled {
            let _ = flush_cfg_conntrack(&old, &lan);
        }
    }
    let cfg = Config::default();
    cfg.save()?;
    firewall::cleanup()?;
    let _ = fs::remove_file(util::applied_sig_path());
    util::write_rule_error("");
    record_action("reset", true, "Configuration reset to defaults");
    write_webui_status();
    Ok(status_json())
}

pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if Path::new(&format!("/proc/{}", pid)).exists() {
        return true;
    }
    if let Some(kill) = util::find_program("kill", &["/bin/kill", "/usr/bin/kill"]) {
        if let Ok(out) = util::run_capture(&kill, &["-0", &pid.to_string()]) {
            return out.success;
        }
    }
    false
}

pub fn read_monitor_pid() -> Option<u32> {
    util::read_to_string_trim(&util::monitor_pid_path()).and_then(|s| s.parse::<u32>().ok())
}

fn looks_like_monitor(pid: u32) -> bool {
    if let Ok(raw) = fs::read(format!("/proc/{}/cmdline", pid)) {
        let args: Vec<&str> = raw
            .split(|b| *b == 0)
            .filter_map(|b| std::str::from_utf8(b).ok())
            .filter(|s| !s.is_empty())
            .collect();
        return args.contains(&"monitor");
    }
    true
}

pub fn monitor_running() -> Option<u32> {
    let pid = read_monitor_pid()?;
    if pid_alive(pid) && looks_like_monitor(pid) {
        Some(pid)
    } else {
        None
    }
}

pub fn write_monitor_pid() -> Result<(), String> {
    util::ensure_dir(&util::runtime_dir())?;
    fs::write(
        util::monitor_pid_path(),
        format!("{}\n", std::process::id()),
    )
    .map_err(|e| format!("Failed to write pid file: {}", e))
}

pub fn remove_monitor_pid() {
    let _ = fs::remove_file(util::monitor_pid_path());
}

fn service_json() -> Value {
    let pid = read_monitor_pid();
    let running = monitor_running().is_some();
    let heartbeat = read_monitor_heartbeat();
    let now = util::now_unix();
    let heartbeat_age = heartbeat.map(|t| now.saturating_sub(t));
    let log_size = fs::metadata(util::monitor_log_path())
        .map(|m| m.len())
        .unwrap_or(0);
    json!({
        "monitor_running": running,
        "pid": if running { pid } else { None },
        "heartbeat": heartbeat,
        "heartbeat_age": heartbeat_age,
        "log_size": log_size,
        "watchdog_cron": watchdog_cron_installed(),
    })
}

pub fn run_monitor() -> Result<(), String> {
    if let Some(pid) = monitor_running() {
        if pid != std::process::id() {
            return Err(format!("Rule monitor is already running (pid {})", pid));
        }
    }
    util::ensure_dir(&util::runtime_dir())?;
    write_monitor_pid()?;
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            remove_monitor_pid();
        }
    }
    let _guard = Guard;
    let mut last_status: Option<Instant> = None;
    loop {
        write_monitor_heartbeat();
        util::rotate_if_large(&util::monitor_log_path(), 64 * 1024);
        let cfg = Config::load();
        let prev_error = util::read_rule_error();
        let res = apply_config(&cfg);
        let (changed, new_error) = match &res {
            Ok(changed) => (*changed, String::new()),
            Err(e) => (false, e.clone()),
        };
        util::write_rule_error(&new_error);

        let secs = cfg.reconcile_interval_secs.clamp(2, 3600);
        let status_secs = secs.saturating_mul(2).clamp(10, 300);
        let now = Instant::now();
        let status_due = last_status
            .map(|t| now.duration_since(t) >= Duration::from_secs(status_secs))
            .unwrap_or(true);
        if status_due || changed || prev_error != new_error {
            write_webui_status();
            last_status = Some(now);
        }
        thread::sleep(Duration::from_secs(secs));
    }
}

pub fn spawn_monitor_daemon() -> Result<u32, String> {
    if let Some(pid) = monitor_running() {
        return Ok(pid);
    }
    util::ensure_dir(&util::runtime_dir())?;
    let exe = if util::bin_path().exists() {
        util::bin_path()
    } else {
        std::env::current_exe()
            .map_err(|e| format!("Unable to determine executable path: {}", e))?
    };
    util::rotate_if_large(&util::monitor_log_path(), 64 * 1024);
    let log_file = fs::File::create(util::monitor_log_path()).ok();
    let mut cmd = Command::new(&exe);
    cmd.arg("monitor")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(match log_file {
            Some(f) => Stdio::from(f),
            None => Stdio::null(),
        });
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                extern "C" {
                    fn setsid() -> i32;
                }
                let _ = setsid();
                Ok(())
            });
        }
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to start rule monitor: {}", e))?;
    thread::sleep(Duration::from_millis(300));
    if let Some(pid) = monitor_running() {
        return Ok(pid);
    }
    let err = util::read_to_string_trim(&util::monitor_log_path()).unwrap_or_default();
    if err.is_empty() {
        Err("Rule monitor failed to start".to_string())
    } else {
        Err(err)
    }
}

pub fn stop_monitor_daemon() {
    let Some(pid) = read_monitor_pid() else {
        return;
    };
    if !pid_alive(pid) || !looks_like_monitor(pid) {
        remove_monitor_pid();
        return;
    }
    if let Some(kill) = util::find_program("kill", &["/bin/kill", "/usr/bin/kill"]) {
        let _ = util::run_capture(&kill, &[&pid.to_string()]);
        for _ in 0..10 {
            if !pid_alive(pid) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if pid_alive(pid) {
            let _ = util::run_capture(&kill, &["-9", &pid.to_string()]);
        }
    }
    remove_monitor_pid();
}

pub fn watchdog() {
    let cfg = Config::load();
    if cfg.enabled {
        let _ = reconcile(&cfg);
    }
    if monitor_running().is_none() {
        let _ = spawn_monitor_daemon();
    }
    ensure_watchdog_cron();
    run_webui_script("mount");
}

pub fn wake() {
    let cfg = Config::load();
    if cfg.enabled {
        let _ = reconcile(&cfg);
    }
    let _ = spawn_monitor_daemon();
    ensure_watchdog_cron();
    run_webui_script("mount");
}

pub fn status_json() -> Value {
    let cfg = Config::load();
    let dev = router::detect_device();
    let wan_res = router::wan_info();
    let lan_res = router::lan_info();

    let wan_val = match &wan_res {
        Ok(w) => json!({
            "ready": true,
            "iface": w.iface,
            "ip": w.ip,
            "protocol": w.protocol,
            "private": w.private,
            "cgnat": w.cgnat,
            "dual_wan": w.dual_wan,
            "public_ipv4": !w.private,
            "ipv6_addr": w.ipv6_addr,
            "ipv6_prefix": w.ipv6_prefix,
            "description": w.description,
            "error": "",
        }),
        Err(e) => json!({
            "ready": false,
            "iface": "",
            "ip": "",
            "protocol": "",
            "private": false,
            "cgnat": false,
            "dual_wan": false,
            "public_ipv4": false,
            "ipv6_addr": "",
            "ipv6_prefix": 0,
            "description": "Not ready",
            "error": e,
        }),
    };
    let lan_val = match &lan_res {
        Ok(l) => json!({
            "ready": true,
            "iface": l.iface,
            "ip": l.ip,
            "prefix": l.prefix,
            "cidr": l.cidr,
            "ipv6_addr": l.ipv6_addr,
            "ipv6_prefix": l.ipv6_prefix,
            "error": "",
        }),
        Err(e) => json!({
            "ready": false,
            "iface": "",
            "ip": "",
            "prefix": 0,
            "cidr": "",
            "ipv6_addr": "",
            "ipv6_prefix": 0,
            "error": e,
        }),
    };
    let lan_cidr = lan_res.as_ref().map(|l| l.cidr.clone()).unwrap_or_default();
    let lan_ip = lan_res.as_ref().map(|l| l.ip.clone()).unwrap_or_default();
    let clients = router::clients_for(lan_res.as_ref().ok(), &cfg.extra_cidrs);
    let allowed_cidrs = match &lan_res {
        Ok(l) => self::allowed_cidrs(&cfg, l),
        Err(_) => cfg.extra_cidrs.clone(),
    };
    let resolved = if cfg.scope.mode == ScopeMode::All {
        router::ResolvedScope::default()
    } else {
        router::resolve_scope(&cfg.scope.devices, &clients, &allowed_cidrs, &lan_ip)
    };
    let wan_ip = wan_res.as_ref().map(|w| w.ip.clone()).unwrap_or_default();
    let extra_candidates: Vec<router::ExtraLanCandidate> =
        router::extra_lan_candidates(lan_res.as_ref().ok())
            .into_iter()
            .filter(|c| wan_ip.is_empty() || !util::cidr_contains(&c.cidr, &wan_ip))
            .collect();

    let active = firewall::is_applied();
    let residual = !cfg.enabled && firewall::has_residual();
    let conflict = firewall::has_foreign_fullcone().unwrap_or(false);
    let traffic = firewall::traffic();
    let upstream = stun::load_cached();
    let rule_error = util::read_rule_error();
    let rule_error_en = rule_error.clone();
    let service = service_json();
    let module = firewall::module_abi_status();
    let last_action = last_action_json();

    let public_ipv4 = wan_val["public_ipv4"].as_bool().unwrap_or(false);
    let cgnat = wan_val["cgnat"].as_bool().unwrap_or(false);
    let ipv6_available = !wan_val["ipv6_addr"].as_str().unwrap_or("").is_empty()
        || !lan_val["ipv6_addr"].as_str().unwrap_or("").is_empty();
    json!({
        "ok": true,
        "active": active,
        "enabled": cfg.enabled,
        "pending": cfg.enabled && !active,
        "residual": residual,
        "conflict": conflict,
        "rule_error": rule_error,
        "rule_error_en": rule_error_en,
        "recent_actions": recent_actions(12),
        "device": dev,
        "module": module,
        "wan": wan_val,
        "lan": lan_val,
        "access": {
            "public_ipv4": public_ipv4,
            "cgnat": cgnat,
            "ipv6": ipv6_available,
        },
        "scope": {
            "mode": cfg.scope.mode.as_str(),
            "devices": cfg.scope.devices,
            "lan_cidr": lan_cidr,
            "cidrs": allowed_cidrs,
            "resolved_count": resolved.resolved_count,
            "online_count": resolved.online_count,
        },
        "extra_cidrs": cfg.extra_cidrs,
        "extra_lan_candidates": extra_candidates,
        "upstream_nat": upstream,
        "traffic": traffic,
        "service": service,
        "last_action": last_action,
        "clients": clients,
        "config": {
            "menu_location": cfg.menu_location,
            "reconcile_interval_secs": cfg.reconcile_interval_secs,
        },
        "conntrack_available": firewall::conntrack_available(),
        "stun_servers": cfg.stun_servers,
    })
}

pub fn run_probe() -> (bool, String) {
    let cfg = Config::load();
    let _ = firewall::ensure_module_loaded();
    let dev = router::detect_device();
    let wan_res = router::wan_info();
    let lan_res = router::lan_info();

    let upstream = match &wan_res {
        Ok(w) => {
            let u = stun::detect(&cfg.stun_servers, &w.ip);
            stun::save_cached(&u);
            u
        }
        Err(_) => stun::UpstreamNat::default(),
    };

    let module = firewall::module_abi_status();
    let mut issues: Vec<String> = Vec::new();
    if !dev.supported {
        issues.push(
            "This firmware lacks the ASUS_FULLCONE_NAT1 kernel acceleration component (xt_ASUS_FULLCONE_NAT1 module and iptables extension required)"
                .into(),
        );
    }
    if module.module_present && !module.ok && !module.target {
        issues.push(format!(
            "Kernel module validation failed: {}",
            module.reason
        ));
    }
    if let Err(e) = &wan_res {
        issues.push(e.clone());
    }
    if let Err(e) = &lan_res {
        issues.push(e.clone());
    }
    if let (Ok(w), Ok(l)) = (&wan_res, &lan_res) {
        if util::cidr_contains(&l.cidr, &w.ip) {
            issues.push("Primary LAN subnet overlaps the WAN subnet".into());
        }
    }
    if firewall::has_foreign_fullcone().unwrap_or(false) {
        issues.push("Conflicting Full Cone / acceleration rules detected".into());
    }
    let active = firewall::is_applied();
    let mut lines = Vec::new();
    lines.push(format!(
        "Device      {} · {} · {}",
        if dev.model.is_empty() {
            "Unknown"
        } else {
            &dev.model
        },
        dev.fw_type,
        if dev.firmware.is_empty() {
            "-"
        } else {
            &dev.firmware
        }
    ));
    lines.push(format!("Kernel      {}", dev.platform));
    if module.module_present {
        lines.push(format!(
            "Module      {} ({})",
            if module.ok {
                "✓ ABI match"
            } else {
                "✗ ABI mismatch"
            },
            module.reason
        ));
    }
    let jffs_scripts = router::nvram_get("jffs2_scripts");
    let scripts_ok = jffs_scripts == "1" || util::scripts_dir().exists();
    lines.push(format!(
        "Boot        {}",
        if scripts_ok {
            "✓ JFFS boot scripts available"
        } else {
            "⚠ Enable JFFS custom scripts (jffs2_scripts=1)"
        }
    ));
    match &wan_res {
        Ok(w) => {
            lines.push(format!("WAN egress  {}", w.description));
            if !w.ipv6_addr.is_empty() {
                lines.push(format!("WAN IPv6    {}/{}", w.ipv6_addr, w.ipv6_prefix));
            }
        }
        Err(_) => lines.push("WAN egress  Not ready".to_string()),
    }
    if upstream.checked {
        lines.push(format!("Upstream    {}", upstream.summary));
    }
    lines.push(format!(
        "Rules       {}",
        if active {
            "active"
        } else if cfg.enabled {
            "enabled, waiting to take effect"
        } else {
            "disabled"
        }
    ));
    let rule_err = util::read_rule_error();
    if !rule_err.is_empty() {
        lines.push(format!("Rule error  {}", rule_err));
    }
    let ok = issues.is_empty();
    if ok {
        lines.push("Result      ✓ Full Cone can be enabled.".to_string());
    } else {
        lines.push(format!(
            "Result      Full Cone cannot be enabled yet: {}",
            issues[0]
        ));
    }
    (ok, lines.join("\n"))
}

pub fn status_text(diagnose: bool) -> String {
    let v = status_json();
    let dev = &v["device"];
    let wan = &v["wan"];
    let scope = &v["scope"];
    let upstream = &v["upstream_nat"];
    let traffic = &v["traffic"];
    let mut lines = Vec::new();
    lines.push(format!(
        "Status      {}",
        if v["active"].as_bool().unwrap_or(false) {
            "○ Full Cone NAT is enabled".to_string()
        } else if v["enabled"].as_bool().unwrap_or(false) {
            "○ Enabled, rules not yet active".to_string()
        } else {
            "○ Rules not active (disabled)".to_string()
        }
    ));
    if let Some(e) = v["rule_error"].as_str() {
        if !e.is_empty() {
            lines.push(format!("Rule error  {}", e));
        }
    }
    if v["residual"].as_bool().unwrap_or(false) {
        lines.push(
            "Residual    Residual rules detected; run asus-fullcone-nat1 recover to clean them"
                .to_string(),
        );
    }
    if v["conflict"].as_bool().unwrap_or(false) {
        lines.push("Conflict    Conflicting Full Cone / acceleration rules detected".to_string());
    }
    lines.push(format!(
        "Device      {} · {} · {}",
        dev["model"].as_str().unwrap_or("-"),
        dev["fw_type"].as_str().unwrap_or("-"),
        dev["firmware"].as_str().unwrap_or("-")
    ));
    lines.push(format!(
        "Kernel      {}",
        dev["platform"].as_str().unwrap_or("-")
    ));
    lines.push(format!(
        "Acceleration {}",
        if dev["supported"].as_bool().unwrap_or(false) {
            "ASUS_FULLCONE_NAT1 target"
        } else {
            "Unavailable (missing ASUS_FULLCONE_NAT1 target / kernel module)"
        }
    ));
    if let Some(module) = v.get("module") {
        if module["module_present"].as_bool().unwrap_or(false) {
            lines.push(format!(
                "Module ABI  {}",
                if module["ok"].as_bool().unwrap_or(false) {
                    format!("✓ {}", module["reason"].as_str().unwrap_or("ABI match"))
                } else {
                    format!("✗ {}", module["reason"].as_str().unwrap_or("ABI mismatch"))
                }
            ));
        }
    }
    lines.push(format!(
        "WAN egress  {}",
        wan["description"].as_str().unwrap_or("Not ready")
    ));
    if let Some(ipv6) = wan["ipv6_addr"].as_str() {
        if !ipv6.is_empty() {
            lines.push(format!(
                "WAN IPv6    {}/{}",
                ipv6,
                wan["ipv6_prefix"].as_u64().unwrap_or(0)
            ));
        }
    }
    if let Some(e) = wan["error"].as_str() {
        if !e.is_empty() {
            lines.push(format!("WAN issue   {}", e));
        }
    }
    lines.push(format!(
        "Scope       {} · {} IPs resolved · {} online",
        scope["mode"].as_str().unwrap_or("-"),
        scope["resolved_count"].as_u64().unwrap_or(0),
        scope["online_count"].as_u64().unwrap_or(0)
    ));
    if upstream["checked"].as_bool().unwrap_or(false) {
        lines.push(format!(
            "Upstream    {}",
            upstream["summary"].as_str().unwrap_or("-")
        ));
    } else {
        lines.push("Upstream    Waiting for probe".to_string());
    }
    lines.push(format!(
        "Traffic     {} outbound packets / {} bytes",
        traffic["tx_pkts"].as_u64().unwrap_or(0),
        traffic["tx_bytes"].as_u64().unwrap_or(0)
    ));
    if let Some(svc) = v.get("service") {
        let running = svc["monitor_running"].as_bool().unwrap_or(false);
        let age = svc["heartbeat_age"].as_u64();
        if running {
            lines.push(format!(
                "Monitor     running (pid {}{})",
                svc["pid"].as_u64().unwrap_or(0),
                age.map(|a| format!(", heartbeat {}s ago", a))
                    .unwrap_or_default()
            ));
        } else {
            lines.push("Monitor     not running".to_string());
        }
    }
    if let Some(last) = v.get("last_action") {
        if !last.is_null() {
            lines.push(format!(
                "Last action {} · {} · {}",
                last["action"].as_str().unwrap_or("-"),
                if last["ok"].as_bool().unwrap_or(false) {
                    "success"
                } else {
                    "failed"
                },
                last["message"].as_str().unwrap_or("")
            ));
        }
    }
    if diagnose {
        lines.push(format!(
            "iptables    {}",
            dev["iptables_version"].as_str().unwrap_or("-")
        ));
        lines.push(format!(
            "STUN servers {}",
            v["stun_servers"]
                .as_array()
                .map(|a| a
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", "))
                .unwrap_or_default()
        ));
        if let Some(rules) = traffic["rules"].as_array() {
            for r in rules {
                lines.push(format!(
                    "Rule count  {} {} → {}: {} packets / {} bytes",
                    r["target"].as_str().unwrap_or("-"),
                    r["source"].as_str().unwrap_or("-"),
                    r["destination"].as_str().unwrap_or("-"),
                    r["pkts"].as_u64().unwrap_or(0),
                    r["bytes"].as_u64().unwrap_or(0)
                ));
            }
        }
        let cron = v["service"]["watchdog_cron"].as_bool().unwrap_or(false);
        lines.push(format!(
            "Watchdog    {}",
            if cron {
                "✓ cron job installed"
            } else {
                "⚠ cron watchdog not installed"
            }
        ));
        wait_for_clients(&mut lines);
    }
    lines.join("\n")
}

fn wait_for_clients(lines: &mut Vec<String>) {
    let lan = router::lan_info().ok();
    let cfg = Config::load();
    let clients = router::clients_for(lan.as_ref(), &cfg.extra_cidrs);
    lines.push(format!(
        "Online      {} clients (leases + ARP)",
        clients.len()
    ));
    for c in clients.iter().take(12) {
        lines.push(format!(
            "           {} {} {} {}",
            if c.online { "●" } else { "○" },
            if c.name.is_empty() { "-" } else { &c.name },
            c.ip,
            c.mac
        ));
    }
}

pub fn run_doctor() -> (bool, String) {
    let (probe_ok, probe_text) = run_probe();
    let v = status_json();
    let mut lines: Vec<String> = Vec::new();
    for line in probe_text.lines() {
        lines.push(line.to_string());
    }
    lines.push("Checks".to_string());
    let mut failed = false;
    let mut check = |ok: bool, text: String| {
        if !ok {
            failed = true;
        }
        lines.push(format!("  [{}] {}", if ok { "✓" } else { "✗" }, text));
    };
    let module = &v["module"];
    if module["module_present"].as_bool().unwrap_or(false) {
        check(
            module["ok"].as_bool().unwrap_or(false),
            format!(
                "Kernel module ABI: {}",
                module["reason"].as_str().unwrap_or("-")
            ),
        );
    }
    let wan_ready = v["wan"]["ready"].as_bool().unwrap_or(false);
    check(
        wan_ready,
        format!(
            "WAN ready: {}",
            v["wan"]["description"].as_str().unwrap_or("-")
        ),
    );
    let lan_ready = v["lan"]["ready"].as_bool().unwrap_or(false);
    check(
        lan_ready,
        format!("LAN ready: {}", v["lan"]["cidr"].as_str().unwrap_or("-")),
    );
    check(
        v["device"]["supported"].as_bool().unwrap_or(false),
        "ASUS_FULLCONE_NAT1 target available".to_string(),
    );
    check(
        !v["conflict"].as_bool().unwrap_or(false),
        "No conflicting Full Cone rules".to_string(),
    );
    let enabled = v["enabled"].as_bool().unwrap_or(false);
    if enabled {
        check(
            v["active"].as_bool().unwrap_or(false),
            "Rules active".to_string(),
        );
        check(
            v["service"]["monitor_running"].as_bool().unwrap_or(false),
            format!(
                "Rule monitor running (pid {})",
                v["service"]["pid"].as_u64().unwrap_or(0)
            ),
        );
    }
    let jffs_ok = router::nvram_get("jffs2_scripts") == "1" || util::scripts_dir().exists();
    check(jffs_ok, "JFFS boot scripts available".to_string());
    if !v["service"]["watchdog_cron"].as_bool().unwrap_or(false) {
        lines.push(
            "  [⚠] cron watchdog not installed (run asus-fullcone-nat1 install or asus-fullcone-nat1 wake to install it)"
                .to_string(),
        );
    }
    if v["wan"]["dual_wan"].as_bool().unwrap_or(false) {
        lines.push("  [⚠] Dual WAN detected; only the active default WAN is managed".to_string());
    }
    lines.push(format!(
        "Result      {}",
        if failed || !probe_ok {
            "✗ Issues need attention"
        } else {
            "✓ Environment is healthy"
        }
    ));
    (probe_ok && !failed, lines.join("\n"))
}

fn tail_lines(text: &str, n: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(n);
    all[start..].join("\n")
}

fn read_tail_file(path: &Path, n: usize) -> String {
    fs::read_to_string(path)
        .map(|s| tail_lines(&s, n))
        .unwrap_or_default()
}

pub fn diagnostic_bundle() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "asus-fullcone-nat1 {} diagnostic bundle\ngenerated={}\n\n",
        env!("CARGO_PKG_VERSION"),
        util::now_unix()
    ));
    out.push_str("## status\n");
    if let Ok(v) = serde_json::to_string_pretty(&status_json()) {
        out.push_str(&v);
        out.push('\n');
    }
    out.push_str("\n## config\n");
    out.push_str(&export_config(None).unwrap_or_default());
    out.push_str("\n\n## module ABI\n");
    if let Ok(v) = serde_json::to_string_pretty(&firewall::module_abi_status()) {
        out.push_str(&v);
        out.push('\n');
    }
    if let Ok(abi) = fs::read_to_string(util::module_abi_path()) {
        out.push_str(&abi);
        out.push('\n');
    }
    out.push_str("\n## nat rules\n");
    out.push_str(&firewall::list_nat().unwrap_or_default().join("\n"));
    out.push_str("\n\n## iptables targets\n");
    out.push_str(&fs::read_to_string("/proc/net/ip_tables_targets").unwrap_or_default());
    out.push_str("\n## last action\n");
    out.push_str(&serde_json::to_string_pretty(&last_action_json()).unwrap_or_default());
    out.push_str("\n\n## actions log (tail)\n");
    out.push_str(&read_tail_file(&util::actions_log_path(), 40));
    out.push_str("\n\n## monitor log (tail)\n");
    out.push_str(&read_tail_file(&util::monitor_log_path(), 40));
    out.push_str("\n\n## dmesg (ASUS_FULLCONE_NAT1 tail)\n");
    if let Some(dmesg) = util::find_program("dmesg", &["/bin/dmesg", "/usr/bin/dmesg"]) {
        if let Ok(o) = util::run_capture(&dmesg, &[]) {
            let filtered: Vec<&str> = o
                .stdout
                .lines()
                .filter(|l| l.contains("ASUS_FULLCONE_NAT1") || l.contains("asus_fullcone_nat1"))
                .collect();
            let start = filtered.len().saturating_sub(30);
            out.push_str(&filtered[start..].join("\n"));
        }
    }
    out.push('\n');
    out
}

pub fn write_diagnostic_bundle(path: Option<&Path>) -> Result<String, String> {
    let text = diagnostic_bundle();
    if let Some(path) = path {
        util::write_atomic(path, text.as_bytes(), Some(0o644))?;
        Ok(format!("Diagnostic bundle written to {}", path.display()))
    } else {
        Ok(text)
    }
}

const HOOK_START: &str = "# >>> asus-fullcone-nat1 >>>";
const HOOK_END: &str = "# <<< asus-fullcone-nat1 <<<";
const LEGACY_HOOK_START: &str = "# >>> nat1 >>>";
const LEGACY_HOOK_END: &str = "# <<< nat1 <<<";

fn hook_block(bin: &Path) -> String {
    format!(
        "{}\nif [ -x \"{bin}\" ]; then\n    \"{bin}\" wake >/dev/null 2>&1 &\nfi\n{}\n",
        HOOK_START,
        HOOK_END,
        bin = bin.display()
    )
}

fn write_hook(path: &Path, block: Option<&str>) -> Result<(), String> {
    let existing = fs::read_to_string(path).ok();
    let mut out_lines: Vec<String> = Vec::new();
    let mut skipping = false;
    if let Some(text) = &existing {
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed == HOOK_START || trimmed == LEGACY_HOOK_START {
                skipping = true;
                continue;
            }
            if trimmed == HOOK_END || trimmed == LEGACY_HOOK_END {
                skipping = false;
                continue;
            }
            if !skipping {
                out_lines.push(line.to_string());
            }
        }
    } else if block.is_some() {
        out_lines.push("#!/bin/sh".to_string());
    }
    if let Some(blk) = block {
        while out_lines
            .last()
            .map(|l| l.trim().is_empty())
            .unwrap_or(false)
        {
            out_lines.pop();
        }
        if !out_lines.is_empty() {
            out_lines.push(String::new());
        }
        for line in blk.lines() {
            out_lines.push(line.to_string());
        }
    } else {
        while out_lines
            .last()
            .map(|l| l.trim().is_empty())
            .unwrap_or(false)
        {
            out_lines.pop();
        }
    }
    let mut content = out_lines.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    util::write_atomic(path, content.as_bytes(), Some(0o755))
}

fn deploy_bundled_artifacts(src_dir: &Path) -> Result<Vec<String>, String> {
    let mut deployed = Vec::new();
    let pairs = [
        (
            "xt_ASUS_FULLCONE_NAT1.ko",
            util::state_dir().join("xt_ASUS_FULLCONE_NAT1.ko"),
        ),
        (
            "xt_ASUS_FULLCONE_NAT1.abi",
            util::state_dir().join("xt_ASUS_FULLCONE_NAT1.abi"),
        ),
        (
            "libxt_ASUS_FULLCONE_NAT1.so",
            util::state_dir()
                .join("xtables")
                .join("libxt_ASUS_FULLCONE_NAT1.so"),
        ),
    ];
    for (name, dst) in pairs {
        let src = src_dir.join(name);
        if src.is_file() && src != dst {
            let data =
                fs::read(&src).map_err(|e| format!("Failed to read {}: {}", src.display(), e))?;
            let mode = if name.ends_with(".so") { 0o755 } else { 0o644 };
            util::write_atomic(&dst, &data, Some(mode))?;
            deployed.push(dst.to_string_lossy().into_owned());
        }
    }
    #[cfg(unix)]
    {
        let xt_dir = util::state_dir().join("xtables");
        if xt_dir.join("libxt_ASUS_FULLCONE_NAT1.so").is_file() {
            let _ = util::ensure_dir(&xt_dir);
            if let Ok(entries) = fs::read_dir("/usr/lib/xtables") {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name == "libxt_ASUS_FULLCONE_NAT1.so" {
                        continue;
                    }
                    let link = xt_dir.join(&name);
                    if !link.exists() {
                        let _ = std::os::unix::fs::symlink(entry.path(), link);
                    }
                }
            }
        }
    }
    Ok(deployed)
}

fn looks_like_legacy_monitor(pid: u32) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    let Ok(raw) = fs::read(format!("/proc/{}/cmdline", pid)) else {
        return false;
    };
    let args: Vec<String> = raw
        .split(|b| *b == 0)
        .filter_map(|b| std::str::from_utf8(b).ok())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    let is_old_bin = args
        .first()
        .map(|p| p == "/jffs/fullcone/nat1" || p.ends_with("/nat1"))
        .unwrap_or(false);
    is_old_bin && args.iter().any(|a| a == "monitor")
}

fn kill_pid_gracefully(pid: u32) {
    let Some(kill) = util::find_program("kill", &["/bin/kill", "/usr/bin/kill"]) else {
        return;
    };
    let _ = util::run_capture(&kill, &[&pid.to_string()]);
    for _ in 0..10 {
        if !pid_alive(pid) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if pid_alive(pid) {
        let _ = util::run_capture(&kill, &["-9", &pid.to_string()]);
    }
}

fn stop_legacy_monitor_daemon() {
    let pid_file = Path::new("/tmp/nat1/monitor.pid");
    if let Some(pid) = fs::read_to_string(pid_file)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
    {
        if pid_alive(pid) && looks_like_legacy_monitor(pid) {
            kill_pid_gracefully(pid);
        }
    }
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            if looks_like_legacy_monitor(pid) {
                kill_pid_gracefully(pid);
            }
        }
    }
    let _ = fs::remove_file(pid_file);
}

fn remove_legacy_cron() {
    if let Some(cru) = cru_program() {
        let _ = util::run_capture(&cru, &["d", "nat1_watchdog"]);
    }
}

fn remove_legacy_files() {
    let mut bases = vec![util::state_dir()];
    let default_base = PathBuf::from("/jffs/fullcone");
    if !bases.contains(&default_base) {
        bases.push(default_base);
    }
    for base in bases {
        for name in [
            "nat1",
            "nat1-service",
            "nat1-webui",
            "nat1.asp",
            "xt_FULLCONENAT.ko",
            "xt_FULLCONENAT.abi",
        ] {
            let _ = fs::remove_file(base.join(name));
        }
        let _ = fs::remove_file(base.join("xtables").join("libxt_FULLCONENAT.so"));
    }
    let web_dir = webui_dir();
    let _ = fs::remove_file(web_dir.join("nat1_status.json"));
    if let Ok(entries) = fs::read_dir(&web_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(".nat1_status.") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    let _ = fs::remove_dir_all("/tmp/nat1");
}

fn cleanup_legacy_install() {
    stop_legacy_monitor_daemon();
    remove_legacy_cron();
    remove_legacy_files();
}

pub fn install() -> Result<String, String> {
    util::ensure_dir(&util::state_dir())?;
    util::ensure_dir(&util::runtime_dir())?;
    stop_monitor_daemon();
    cleanup_legacy_install();

    let dst = util::bin_path();
    let src = std::env::current_exe()
        .map_err(|e| format!("Unable to determine executable path: {}", e))?;
    let bundle_dir = src
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    if src != dst {
        let data = fs::read(&src)
            .map_err(|e| format!("Failed to read executable {}: {}", src.display(), e))?;
        util::write_atomic(&dst, &data, Some(0o755))?;
    }
    let deployed_artifacts = deploy_bundled_artifacts(&bundle_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dst, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to set permissions: {}", e))?;
    }

    if !util::config_path().exists() {
        with_config_lock(|| {
            if !util::config_path().exists() {
                Config::default().save()?;
            }
            Ok(())
        })?;
    }

    let scripts = util::scripts_dir();
    util::ensure_dir(&scripts)?;
    let block = hook_block(&dst);
    write_hook(&scripts.join("services-start"), Some(&block))?;
    write_hook(&scripts.join("nat-start"), Some(&block))?;
    write_hook(&scripts.join("firewall-start"), Some(&block))?;

    util::write_atomic(
        &util::state_dir().join("asus-fullcone-nat1.asp"),
        UI_ASP.as_bytes(),
        Some(0o644),
    )?;
    util::write_atomic(
        &util::state_dir().join("asus-fullcone-nat1-webui"),
        UI_WEBUI.as_bytes(),
        Some(0o755),
    )?;
    util::write_atomic(
        &util::state_dir().join("asus-fullcone-nat1-service"),
        UI_SERVICE.as_bytes(),
        Some(0o755),
    )?;
    let service_script = util::state_dir().join("asus-fullcone-nat1-service");
    let service_block = format!(
        "{}\nif [ \"$2\" = asus_fullcone_nat1 ]; then\n    {} \"$@\" >/dev/null 2>&1 &\nfi\n{}\n",
        HOOK_START,
        service_script.display(),
        HOOK_END
    );
    write_hook(&scripts.join("service-event"), Some(&service_block))?;

    ensure_watchdog_cron();
    let daemon_msg = match spawn_monitor_daemon() {
        Ok(pid) => format!("Rule monitor started (pid {})", pid),
        Err(e) => format!("Rule monitor not started: {}", e),
    };
    run_webui_script("mount");
    let menu = Config::load().menu_location;
    let artifacts_msg = if deployed_artifacts.is_empty() {
        String::new()
    } else {
        format!(
            "\nBundled module/extension artifacts deployed: {}",
            deployed_artifacts.join(", ")
        )
    };
    Ok(format!(
        "Installed to {}\nBoot persistence configured: services-start, nat-start, firewall-start, service-event\nAdmin page embedded in router menu ({} → Full Cone (NAT1))\ncron watchdog: checks rules, monitor and menu every 5 minutes{}\n{}",
        dst.display(),
        menu,
        artifacts_msg,
        daemon_msg
    ))
}

pub fn uninstall() -> Result<String, String> {
    run_webui_script("remove");
    remove_watchdog_cron();
    stop_monitor_daemon();
    cleanup_legacy_install();
    if let Ok(lan) = router::lan_info() {
        let cfg = Config::load();
        let _ = flush_cfg_conntrack(&cfg, &lan);
    }
    let _ = firewall::cleanup();
    util::write_rule_error("");

    let scripts = util::scripts_dir();
    for name in [
        "services-start",
        "nat-start",
        "firewall-start",
        "service-event",
    ] {
        let path = scripts.join(name);
        if path.exists() {
            let _ = write_hook(&path, None);
        }
    }
    let _ = fs::remove_file(util::state_dir().join("asus-fullcone-nat1.asp"));
    let _ = fs::remove_file(util::state_dir().join("asus-fullcone-nat1-webui"));
    let _ = fs::remove_file(util::state_dir().join("asus-fullcone-nat1-service"));
    let _ = fs::remove_file(util::bin_path());
    let _ = fs::remove_file(util::config_path());
    let _ = fs::remove_file(util::upstream_cache_path());
    let _ = fs::remove_file(util::monitor_pid_path());
    let _ = fs::remove_file(util::monitor_log_path());
    let _ = fs::remove_file(util::rule_error_path());
    let _ = fs::remove_file(util::applied_sig_path());
    let _ = fs::remove_file(util::lock_path());
    let _ = fs::remove_file(util::last_action_path());
    let _ = fs::remove_file(util::actions_log_path());
    let _ = fs::remove_file(util::monitor_heartbeat_path());
    let _ = fs::remove_dir(util::runtime_dir());
    let _ = fs::remove_dir(util::state_dir());
    Ok("Uninstalled: rules, boot persistence, program and configuration cleaned up".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_block_replace_and_remove() {
        let dir =
            std::env::temp_dir().join(format!("asus-fullcone-nat1-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("services-start");
        fs::write(
            &path,
            "#!/bin/sh\necho hi\n# >>> nat1 >>>\n/jffs/fullcone/nat1 wake\n# <<< nat1 <<<\necho tail\n",
        )
        .unwrap();
        let block = hook_block(Path::new("/jffs/fullcone/asus-fullcone-nat1"));
        write_hook(&path, Some(&block)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("echo hi"));
        assert!(text.contains("echo tail"));
        assert!(!text.contains(LEGACY_HOOK_START));
        assert!(!text.contains("/jffs/fullcone/nat1 wake"));
        assert_eq!(text.matches(HOOK_START).count(), 1);
        write_hook(&path, Some(&block)).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches(HOOK_START).count(), 1);
        assert!(!text.contains(LEGACY_HOOK_START));
        write_hook(&path, None).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains(HOOK_START));
        assert!(text.contains("echo hi"));
        assert!(text.contains("echo tail"));
        let _ = fs::remove_dir_all(&dir);
    }
}
