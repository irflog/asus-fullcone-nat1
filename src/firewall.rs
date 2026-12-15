use serde::Serialize;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crate::config::ScopeMode;
use crate::util;

pub const CHAIN: &str = "ASUS_FULLCONE_NAT1_FC";
pub const PRE_CHAIN: &str = "ASUS_FULLCONE_NAT1_PRE";
pub const LEGACY_CHAIN: &str = "NAT1_FC";
pub const LEGACY_PRE_CHAIN: &str = "NAT1_PRE";
pub const TARGET: &str = "ASUS_FULLCONE_NAT1";
const IPT_FALLBACKS: &[&str] = &[
    "/usr/sbin/iptables",
    "/usr/bin/iptables",
    "/sbin/iptables",
    "/bin/iptables",
];

pub fn iptables_path() -> Result<String, String> {
    util::find_program("iptables", IPT_FALLBACKS)
        .ok_or_else(|| "iptables command not found".to_string())
}

const CONNTRACK_FALLBACKS: &[&str] = &[
    "/usr/sbin/conntrack",
    "/usr/bin/conntrack",
    "/sbin/conntrack",
    "/bin/conntrack",
];

#[derive(Serialize, Clone, Debug, Default)]
pub struct ModuleAbi {
    pub module_present: bool,
    pub abi_present: bool,
    pub loaded: bool,
    pub target: bool,
    pub ok: bool,
    pub reason: String,
    #[serde(default)]
    pub reason_en: String,
    pub expected_kernel: String,
    pub running_kernel: String,
    pub expected_config: String,
    pub running_config: String,
    pub expected_version: String,
    pub running_version: String,
}

fn module_loaded() -> bool {
    PathBuf::from("/sys/module/xt_ASUS_FULLCONE_NAT1").exists()
}

pub fn module_abi_status() -> ModuleAbi {
    let module = util::module_path();
    let abi = util::module_abi_path();
    let mut st = ModuleAbi {
        module_present: module.is_file(),
        abi_present: abi.is_file(),
        loaded: module_loaded(),
        target: asus_fullcone_nat1_available(),
        ..Default::default()
    };
    st.running_kernel = util::kernel_release();
    st.running_config = util::kernel_config_fnv_cached().unwrap_or_default();
    st.running_version = util::kernel_version_fnv_cached().unwrap_or_default();

    if !st.module_present {
        st.ok = st.target;
        st.reason = if st.target {
            "Using firmware built-in ASUS_FULLCONE_NAT1 target".to_string()
        } else {
            "xt_ASUS_FULLCONE_NAT1.ko not found and firmware has no built-in ASUS_FULLCONE_NAT1 target"
                .to_string()
        };
        st.reason_en = st.reason.clone();
        return st;
    }
    if !st.abi_present {
        st.ok = false;
        st.reason = "Missing ABI marker xt_ASUS_FULLCONE_NAT1.abi; refusing to load kernel module"
            .to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    if let Ok(text) = fs::read_to_string(&abi) {
        for line in text.lines() {
            let line = line.trim();
            if let Some(v) = line.strip_prefix("kernel=") {
                st.expected_kernel = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("config_fnv=") {
                st.expected_config = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("version_fnv=") {
                st.expected_version = v.trim().to_string();
            }
        }
    }
    if st.expected_kernel.is_empty()
        || st.expected_config.is_empty()
        || st.expected_version.is_empty()
    {
        st.ok = false;
        st.reason = "Invalid ABI marker file or missing version_fnv".to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    if st.expected_kernel != st.running_kernel {
        st.ok = false;
        st.reason = format!(
            "Kernel release mismatch (module {}, running {})",
            st.expected_kernel, st.running_kernel
        );
        st.reason_en = st.reason.clone();
        return st;
    }
    if st.running_config.is_empty() {
        st.ok = false;
        st.reason =
            "Unable to read running kernel config; refusing to load unverified module".to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    if st.expected_config != st.running_config {
        st.ok = false;
        st.reason = "Kernel config fingerprint mismatch; module may be incompatible".to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    if st.running_version.is_empty() {
        st.ok = false;
        st.reason =
            "Unable to read running kernel build fingerprint; refusing to load module".to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    if st.expected_version != st.running_version {
        st.ok = false;
        st.reason = "Kernel build fingerprint mismatch; module may be incompatible".to_string();
        st.reason_en = st.reason.clone();
        return st;
    }
    st.ok = true;
    st.reason = "Kernel release, config and build fingerprint match".to_string();
    st.reason_en = st.reason.clone();
    st
}

pub fn conntrack_available() -> bool {
    conntrack_path().is_some()
}

fn conntrack_path() -> Option<String> {
    if let Some(v) = env::var_os("ASUS_FULLCONE_NAT1_CONNTRACK") {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    util::find_program("conntrack", CONNTRACK_FALLBACKS)
}

#[derive(Clone, Debug)]
struct CtEntry {
    orig_src: String,
    orig_dst: String,
    orig_sport: String,
    orig_dport: String,
    reply_src: String,
    reply_dst: String,
    reply_sport: String,
    reply_dport: String,
}

fn parse_conntrack_line(line: &str) -> Option<CtEntry> {
    let mut vals: Vec<String> = Vec::new();
    for tok in line.split_whitespace() {
        for key in ["src=", "dst=", "sport=", "dport="] {
            if let Some(v) = tok.strip_prefix(key) {
                if !v.is_empty() {
                    vals.push(v.to_string());
                }
            }
        }
        if vals.len() >= 8 {
            break;
        }
    }
    if vals.len() < 8 {
        return None;
    }
    Some(CtEntry {
        orig_src: vals[0].clone(),
        orig_dst: vals[1].clone(),
        orig_sport: vals[2].clone(),
        orig_dport: vals[3].clone(),
        reply_src: vals[4].clone(),
        reply_dst: vals[5].clone(),
        reply_sport: vals[6].clone(),
        reply_dport: vals[7].clone(),
    })
}

fn mappings_file() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_MAPPINGS_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/proc/asus_fullcone_nat1_mappings"))
}

#[derive(Clone, Debug)]
struct MappingTuple {
    orig_src: String,
    orig_sport: String,
    orig_dst: String,
    orig_dport: String,
}

fn parse_mapping_line(line: &str) -> Option<MappingTuple> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    if toks.len() < 4 {
        return None;
    }
    if util::parse_ipv4(toks[0]).is_none() || util::parse_ipv4(toks[2]).is_none() {
        return None;
    }
    if toks[1].parse::<u16>().is_err() || toks[3].parse::<u16>().is_err() {
        return None;
    }
    Some(MappingTuple {
        orig_src: toks[0].to_string(),
        orig_sport: toks[1].to_string(),
        orig_dst: toks[2].to_string(),
        orig_dport: toks[3].to_string(),
    })
}

fn delete_conntrack_orig_tuple(prog: &str, t: &MappingTuple) -> bool {
    util::run_capture(
        prog,
        &[
            "-D",
            "-p",
            "udp",
            "--orig-src",
            &t.orig_src,
            "--orig-dst",
            &t.orig_dst,
            "--orig-port-src",
            &t.orig_sport,
            "--orig-port-dst",
            &t.orig_dport,
        ],
    )
    .map(|o| o.success)
    .unwrap_or(false)
}

fn scope_contains(
    ip: &str,
    lan_cidrs: &[String],
    router_ip: &str,
    mode: ScopeMode,
    resolved_ips: &[String],
) -> bool {
    if ip == router_ip || !util::cidr_contains_any(lan_cidrs, ip) {
        return false;
    }
    match mode {
        ScopeMode::All => true,
        ScopeMode::Whitelist => resolved_ips.iter().any(|v| v == ip),
        ScopeMode::Blacklist => !resolved_ips.iter().any(|v| v == ip),
    }
}

pub fn flush_conntrack_scope(
    lan_cidrs: &[String],
    router_ip: &str,
    mode: ScopeMode,
    resolved_ips: &[String],
) -> usize {
    let Some(prog) = conntrack_path() else {
        return 0;
    };

    if let Ok(text) = fs::read_to_string(mappings_file()) {
        let mut seen: Vec<String> = Vec::new();
        let mut deleted = 0usize;
        for line in text.lines() {
            let Some(m) = parse_mapping_line(line) else {
                continue;
            };
            if !scope_contains(&m.orig_src, lan_cidrs, router_ip, mode, resolved_ips) {
                continue;
            }
            if util::cidr_contains_any(lan_cidrs, &m.orig_dst) {
                continue;
            }
            let key = format!(
                "{} {} {} {}",
                m.orig_src, m.orig_dst, m.orig_sport, m.orig_dport
            );
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            if delete_conntrack_orig_tuple(&prog, &m) {
                deleted += 1;
            }
        }
        return deleted;
    }

    let Ok(out) = util::run_capture(&prog, &["-L", "-p", "udp"]) else {
        return 0;
    };
    if !out.success {
        return 0;
    }
    let mut deleted = 0usize;
    for line in out.stdout.lines() {
        let Some(ct) = parse_conntrack_line(line) else {
            continue;
        };
        if !scope_contains(&ct.orig_src, lan_cidrs, router_ip, mode, resolved_ips) {
            continue;
        }
        if util::cidr_contains_any(lan_cidrs, &ct.orig_dst) {
            continue;
        }
        let status = util::run_capture(
            &prog,
            &[
                "-D",
                "-p",
                "udp",
                "--orig-src",
                &ct.orig_src,
                "--orig-dst",
                &ct.orig_dst,
                "--orig-port-src",
                &ct.orig_sport,
                "--orig-port-dst",
                &ct.orig_dport,
                "--reply-src",
                &ct.reply_src,
                "--reply-dst",
                &ct.reply_dst,
                "--reply-port-src",
                &ct.reply_sport,
                "--reply-port-dst",
                &ct.reply_dport,
            ],
        );
        if status.map(|o| o.success).unwrap_or(false) {
            deleted += 1;
        }
    }
    deleted
}

fn managed_xtables_dir() -> Option<String> {
    if env::var_os("XTABLES_LIBDIR").is_some() {
        return None;
    }
    let dir = util::state_dir().join("xtables");
    if dir.join("libxt_ASUS_FULLCONE_NAT1.so").exists() {
        Some(dir.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn run_iptables_program(program: &str, args: &[&str]) -> std::io::Result<util::CmdOutput> {
    match managed_xtables_dir() {
        Some(dir) => util::run_capture_with_env(program, args, &[("XTABLES_LIBDIR", dir.as_str())]),
        None => util::run_capture(program, args),
    }
}

fn iptables(args: &[&str]) -> Result<util::CmdOutput, String> {
    let prog = iptables_path()?;
    let mut full = vec!["-t", "nat"];
    full.extend_from_slice(args);
    run_iptables_program(&prog, &full).map_err(|e| format!("Failed to run iptables: {}", e))
}

fn iptables_ok(args: &[&str]) -> Result<(), String> {
    let out = iptables(args)?;
    if out.success {
        Ok(())
    } else {
        Err(format!(
            "iptables {} failed: {}",
            args.join(" "),
            out.stderr.trim()
        ))
    }
}

pub fn version() -> String {
    let Ok(prog) = iptables_path() else {
        return String::new();
    };
    util::run_capture(&prog, &["--version"])
        .ok()
        .map(|o| util::first_line(&o.stdout))
        .unwrap_or_default()
}

pub fn ensure_module_loaded() -> Result<(), String> {
    if asus_fullcone_nat1_available() {
        return Ok(());
    }
    let path = util::module_path();
    if !path.exists() {
        return Ok(());
    }
    let abi = module_abi_status();
    if !abi.ok && env::var_os("ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE").is_none() {
        return Err(format!(
            "{}. Refusing to insmod an incompatible kernel module to avoid a crash; rebuild against the GPL source matching the running firmware and regenerate xt_ASUS_FULLCONE_NAT1.abi.",
            abi.reason
        ));
    }
    let prog = util::find_program(
        "insmod",
        &[
            "/sbin/insmod",
            "/usr/sbin/insmod",
            "/bin/insmod",
            "/usr/bin/insmod",
        ],
    )
    .ok_or_else(|| "insmod command not found".to_string())?;
    let path_s = path.to_string_lossy().into_owned();
    let out = util::run_capture(&prog, &[path_s.as_str()])
        .map_err(|e| format!("Failed to run insmod: {}", e))?;
    if !out.success {
        return Err(format!(
            "Failed to load xt_ASUS_FULLCONE_NAT1.ko: {}",
            out.stderr.trim()
        ));
    }
    if !asus_fullcone_nat1_available() {
        return Err(
            "xt_ASUS_FULLCONE_NAT1.ko loaded but the ASUS_FULLCONE_NAT1 target was not registered"
                .to_string(),
        );
    }
    Ok(())
}

fn targets_file() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_TARGETS_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/proc/net/ip_tables_targets"))
}

pub fn asus_fullcone_nat1_available() -> bool {
    if iptables_path().is_err() {
        return false;
    }
    let Ok(text) = fs::read_to_string(targets_file()) else {
        return false;
    };
    text.split(|c: char| c.is_whitespace() || c == '\0')
        .any(|t| t == TARGET)
}

pub fn supports_fullcone() -> bool {
    asus_fullcone_nat1_available()
}

pub fn list_nat() -> Result<Vec<String>, String> {
    let out = iptables(&["-S"])?;
    if !out.success {
        return Err(format!("Failed to read NAT rules: {}", out.stderr.trim()));
    }
    Ok(out.stdout.lines().map(|s| s.to_string()).collect())
}

fn line_is_our_rule(line: &str) -> bool {
    [CHAIN, PRE_CHAIN, LEGACY_CHAIN, LEGACY_PRE_CHAIN]
        .iter()
        .any(|chain| line.starts_with(&format!("-A {} ", chain)))
}

fn line_is_own_chain_jump(line: &str) -> bool {
    let toks: Vec<&str> = line.split_whitespace().collect();
    toks.windows(2).any(|w| {
        (w[0] == "-j" || w[0] == "-g")
            && [CHAIN, PRE_CHAIN, LEGACY_CHAIN, LEGACY_PRE_CHAIN].contains(&w[1])
    })
}

fn line_jumps_to(line: &str, chain: &str, target: &str) -> bool {
    if !line.starts_with(&format!("-A {} ", chain)) {
        return false;
    }
    let toks: Vec<&str> = line.split_whitespace().collect();
    toks.windows(2)
        .any(|w| (w[0] == "-j" || w[0] == "-g") && w[1] == target)
}

pub fn has_foreign_fullcone() -> Result<bool, String> {
    let lines = list_nat()?;
    for line in lines {
        if line_is_our_rule(&line) || line_is_own_chain_jump(&line) {
            continue;
        }
        let low = line.to_ascii_lowercase();
        let toks: Vec<&str> = line.split_whitespace().collect();
        let jumps_to_fullcone = toks.windows(2).any(|w| {
            (w[0] == "-j" || w[0] == "-g") && w[1].to_ascii_lowercase().contains("fullcone")
        });
        if low.contains("--mode fullcone") || jumps_to_fullcone {
            return Ok(true);
        }
    }
    Ok(false)
}

fn chain_or_jump_present(lines: &[String], chain: &str) -> bool {
    let new_chain = format!("-N {}", chain);
    let rule_prefix = format!("-A {} ", chain);
    lines.iter().any(|l| {
        l.trim() == new_chain
            || l.starts_with(&rule_prefix)
            || l.split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| (w[0] == "-j" || w[0] == "-g") && w[1] == chain)
    })
}

pub fn has_residual() -> bool {
    list_nat()
        .map(|lines| {
            chain_or_jump_present(&lines, CHAIN)
                || chain_or_jump_present(&lines, PRE_CHAIN)
                || chain_or_jump_present(&lines, LEGACY_CHAIN)
                || chain_or_jump_present(&lines, LEGACY_PRE_CHAIN)
        })
        .unwrap_or(false)
}

pub fn is_applied() -> bool {
    let Ok(post) = iptables(&["-C", "POSTROUTING", "-j", CHAIN]) else {
        return false;
    };
    if !post.success {
        return false;
    }
    let Ok(pre) = iptables(&["-S", "PREROUTING"]) else {
        return false;
    };
    pre.success
        && pre
            .stdout
            .lines()
            .any(|l| line_jumps_to(l, "PREROUTING", PRE_CHAIN))
}

pub fn build_rules(
    wan_if: &str,
    lan_cidrs: &[String],
    router_ip: &str,
    mode: ScopeMode,
    resolved_ips: &[String],
) -> Vec<Vec<String>> {
    let mut rules: Vec<Vec<String>> = Vec::new();
    let fullcone = |src: &str| -> Vec<String> {
        vec![
            "-A".into(),
            CHAIN.into(),
            "-s".into(),
            src.into(),
            "-o".into(),
            wan_if.into(),
            "-j".into(),
            TARGET.into(),
        ]
    };
    let exclude = |src: &str| -> Vec<String> {
        vec![
            "-A".into(),
            CHAIN.into(),
            "-s".into(),
            src.into(),
            "-o".into(),
            wan_if.into(),
            "-j".into(),
            "RETURN".into(),
        ]
    };
    let router_rule = || -> Option<Vec<String>> {
        if router_ip.is_empty() {
            None
        } else {
            Some(exclude(&format!("{}/32", router_ip)))
        }
    };
    match mode {
        ScopeMode::All => {
            if let Some(r) = router_rule() {
                rules.push(r);
            }
            for cidr in lan_cidrs {
                rules.push(fullcone(cidr));
            }
        }
        ScopeMode::Whitelist => {
            for ip in resolved_ips {
                rules.push(fullcone(&format!("{}/32", ip)));
            }
        }
        ScopeMode::Blacklist => {
            for ip in resolved_ips {
                rules.push(exclude(&format!("{}/32", ip)));
            }
            if let Some(r) = router_rule() {
                rules.push(r);
            }
            for cidr in lan_cidrs {
                rules.push(fullcone(cidr));
            }
        }
    }
    rules
}

fn remove_jumps(chain: &str, target: &str) -> Result<(), String> {
    for _ in 0..64 {
        let list = iptables(&["-S", chain])?;
        if !list.success {
            return Ok(());
        }
        let Some(line) = list
            .stdout
            .lines()
            .find(|l| line_jumps_to(l, chain, target))
        else {
            return Ok(());
        };
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 4 || toks[0] != "-A" {
            return Ok(());
        }
        let mut args: Vec<&str> = vec!["-D", chain];
        args.extend_from_slice(&toks[2..]);
        iptables_ok(&args)?;
    }
    Ok(())
}

fn ensure_jump_first(chain: &str, target: &str, match_args: &[&str]) -> Result<(), String> {
    let list = iptables(&["-S", chain])?;
    let first_rule = list
        .stdout
        .lines()
        .find(|l| l.starts_with(&format!("-A {} ", chain)))
        .map(|s| s.trim().to_string());
    let want = if match_args.is_empty() {
        format!("-A {} -j {}", chain, target)
    } else {
        format!("-A {} {} -j {}", chain, match_args.join(" "), target)
    };
    if first_rule.as_deref() == Some(want.as_str()) {
        return Ok(());
    }
    remove_jumps(chain, target)?;
    let mut args: Vec<&str> = vec!["-I", chain, "1"];
    args.extend_from_slice(match_args);
    args.push("-j");
    args.push(target);
    iptables_ok(&args)
}

pub fn apply(
    wan_if: &str,
    lan_cidrs: &[String],
    router_ip: &str,
    mode: ScopeMode,
    resolved_ips: &[String],
) -> Result<(), String> {
    if !asus_fullcone_nat1_available() {
        return Err(
            "This firmware lacks the ASUS_FULLCONE_NAT1 kernel acceleration component (ASUS_FULLCONE_NAT1 is not in /proc/net/ip_tables_targets); Full Cone NAT cannot be enabled without the matching xt_ASUS_FULLCONE_NAT1 module and iptables extension"
                .into(),
        );
    }
    let _lock = util::FileLock::acquire(&util::lock_path(), Duration::from_secs(5))?;
    if has_foreign_fullcone()? {
        return Err(
            "Conflicting Full Cone / acceleration rules detected; disable other plugins first"
                .into(),
        );
    }

    let _ = iptables(&["-N", CHAIN]);
    let _ = iptables(&["-N", PRE_CHAIN]);
    iptables_ok(&["-F", CHAIN])?;
    iptables_ok(&["-F", PRE_CHAIN])?;

    let rules = build_rules(wan_if, lan_cidrs, router_ip, mode, resolved_ips);
    for rule in &rules {
        let refs: Vec<&str> = rule.iter().map(String::as_str).collect();
        if let Err(e) = iptables_ok(&refs) {
            let _ = cleanup_nolock();
            return Err(e);
        }
    }
    if let Err(e) = iptables_ok(&["-A", PRE_CHAIN, "-j", TARGET]) {
        let _ = cleanup_nolock();
        return Err(e);
    }

    if let Err(e) = ensure_jump_first("POSTROUTING", CHAIN, &[]) {
        let _ = cleanup_nolock();
        return Err(e);
    }
    if let Err(e) = ensure_jump_first("PREROUTING", PRE_CHAIN, &["-i", wan_if]) {
        let _ = cleanup_nolock();
        return Err(e);
    }
    cleanup_legacy_nolock();
    Ok(())
}

fn cleanup_legacy_nolock() {
    let _ = remove_jumps("POSTROUTING", LEGACY_CHAIN);
    let _ = remove_jumps("PREROUTING", LEGACY_PRE_CHAIN);
    for chain in [LEGACY_PRE_CHAIN, LEGACY_CHAIN] {
        let _ = iptables(&["-F", chain]);
        let _ = iptables(&["-X", chain]);
    }
}

fn cleanup_nolock() -> Result<(), String> {
    let _ = remove_jumps("POSTROUTING", CHAIN);
    let _ = remove_jumps("PREROUTING", PRE_CHAIN);
    let _ = iptables(&["-F", PRE_CHAIN]);
    let _ = iptables(&["-X", PRE_CHAIN]);
    let _ = iptables(&["-F", CHAIN]);
    let _ = iptables(&["-X", CHAIN]);
    cleanup_legacy_nolock();
    Ok(())
}

pub fn cleanup() -> Result<(), String> {
    if iptables_path().is_err() {
        return Ok(());
    }
    let _lock = util::FileLock::acquire(&util::lock_path(), Duration::from_secs(5))?;
    cleanup_nolock()
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Traffic {
    pub available: bool,
    pub rx_bytes: u64,
    pub rx_pkts: u64,
    pub tx_bytes: u64,
    pub tx_pkts: u64,
    #[serde(default)]
    pub rules: Vec<RuleStat>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RuleStat {
    pub target: String,
    pub source: String,
    pub destination: String,
    pub pkts: u64,
    pub bytes: u64,
}

pub fn rule_stats() -> Vec<RuleStat> {
    let Ok(out) = iptables(&["-L", CHAIN, "-v", "-x", "-n"]) else {
        return Vec::new();
    };
    if !out.success {
        return Vec::new();
    }
    let mut rules = Vec::new();
    for line in out.stdout.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 3 {
            continue;
        }
        let (Ok(p), Ok(b)) = (toks[0].parse::<u64>(), toks[1].parse::<u64>()) else {
            continue;
        };
        let target = toks[2];
        if target != TARGET && target != "RETURN" {
            continue;
        }
        let source = toks.get(7).copied().unwrap_or("-");
        let destination = toks.get(8).copied().unwrap_or("-");
        rules.push(RuleStat {
            target: target.to_string(),
            source: source.to_string(),
            destination: destination.to_string(),
            pkts: p,
            bytes: b,
        });
    }
    rules
}

pub fn traffic() -> Traffic {
    let rules = rule_stats();
    let mut t = Traffic::default();
    let mut found = false;
    for r in &rules {
        if r.target != TARGET {
            continue;
        }
        t.tx_pkts = t.tx_pkts.saturating_add(r.pkts);
        t.tx_bytes = t.tx_bytes.saturating_add(r.bytes);
        found = true;
    }
    t.available = found;
    t.rules = rules;
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(rules: Vec<Vec<String>>) -> Vec<String> {
        rules.into_iter().map(|r| r.join(" ")).collect()
    }

    #[test]
    fn rules_all_mode() {
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let r = strings(build_rules(
            "ppp0",
            &cidrs,
            "192.168.50.1",
            ScopeMode::All,
            &[],
        ));
        assert_eq!(
            r,
            vec![
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.1/32 -o ppp0 -j RETURN",
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.0/24 -o ppp0 -j ASUS_FULLCONE_NAT1",
            ]
        );
        let without_router = strings(build_rules("ppp0", &cidrs, "", ScopeMode::All, &[]));
        assert_eq!(
            without_router,
            vec!["-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.0/24 -o ppp0 -j ASUS_FULLCONE_NAT1"]
        );
    }

    #[test]
    fn rules_whitelist_mode() {
        let ips = vec!["192.168.50.10".to_string(), "192.168.50.11".to_string()];
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let r = strings(build_rules(
            "ppp0",
            &cidrs,
            "192.168.50.1",
            ScopeMode::Whitelist,
            &ips,
        ));
        assert_eq!(
            r,
            vec![
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.10/32 -o ppp0 -j ASUS_FULLCONE_NAT1",
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.11/32 -o ppp0 -j ASUS_FULLCONE_NAT1",
            ]
        );
    }

    #[test]
    fn rules_blacklist_mode() {
        let ips = vec!["192.168.50.10".to_string()];
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let r = strings(build_rules(
            "ppp0",
            &cidrs,
            "192.168.50.1",
            ScopeMode::Blacklist,
            &ips,
        ));
        assert_eq!(
            r,
            vec![
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.10/32 -o ppp0 -j RETURN",
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.1/32 -o ppp0 -j RETURN",
                "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.0/24 -o ppp0 -j ASUS_FULLCONE_NAT1",
            ]
        );
    }

    #[test]
    fn conntrack_line_parser() {
        let line = "udp 17 14 src=192.168.50.150 dst=114.114.114.114 sport=55791 dport=53 packets=1 bytes=86 src=114.114.114.114 dst=100.64.0.2 sport=53 dport=55791 packets=1 bytes=142 mark=1 use=1";
        let ct = parse_conntrack_line(line).unwrap();
        assert_eq!(ct.orig_src, "192.168.50.150");
        assert_eq!(ct.orig_dport, "53");
        assert_eq!(ct.reply_dst, "100.64.0.2");
        assert_eq!(ct.reply_sport, "53");
        let cidrs = vec!["192.168.50.0/24".to_string()];
        assert!(scope_contains(
            "192.168.50.150",
            &cidrs,
            "192.168.50.1",
            ScopeMode::All,
            &[]
        ));
        assert!(!scope_contains(
            "192.168.50.1",
            &cidrs,
            "192.168.50.1",
            ScopeMode::All,
            &[]
        ));
    }

    #[test]
    fn flush_conntrack_uses_exact_tuple_for_scope() {
        use std::os::unix::fs::PermissionsExt;
        let _env_guard = util::TEST_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!(
            "asus-fullcone-nat1-ct-test-{}-{}",
            std::process::id(),
            util::now_unix()
        ));
        let _ = fs::create_dir_all(&base);
        let log = base.join("deleted.log");
        let script = base.join("fake-conntrack.sh");
        let body = format!(
            "#!/bin/sh\nif [ \"$1\" = \"-L\" ]; then\ncat <<'EOF'\nudp 17 14 src=192.168.50.10 dst=203.0.113.7 sport=1234 dport=53 packets=1 bytes=60 src=203.0.113.7 dst=100.64.0.2 sport=53 dport=1234 packets=1 bytes=60\nudp 17 14 src=192.168.50.10 dst=192.168.50.20 sport=1234 dport=53 packets=1 bytes=60 src=192.168.50.20 dst=192.168.50.10 sport=53 dport=1234 packets=1 bytes=60\nudp 17 14 src=192.168.50.1 dst=203.0.113.7 sport=1234 dport=53 packets=1 bytes=60 src=203.0.113.7 dst=100.64.0.2 sport=53 dport=1234 packets=1 bytes=60\nudp 17 14 src=192.168.50.11 dst=203.0.113.7 sport=1234 dport=53 packets=1 bytes=60 src=203.0.113.7 dst=100.64.0.2 sport=53 dport=1234 packets=1 bytes=60\nEOF\nelse\necho \"$@\" >> \"{}\"\nfi\n",
            log.display()
        );
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var("ASUS_FULLCONE_NAT1_CONNTRACK", &script);
        let missing_map = base.join("missing.mappings");
        std::env::set_var("ASUS_FULLCONE_NAT1_MAPPINGS_FILE", &missing_map);
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let n = flush_conntrack_scope(
            &cidrs,
            "192.168.50.1",
            ScopeMode::Whitelist,
            &["192.168.50.10".to_string()],
        );
        std::env::remove_var("ASUS_FULLCONE_NAT1_CONNTRACK");
        std::env::remove_var("ASUS_FULLCONE_NAT1_MAPPINGS_FILE");
        assert_eq!(n, 1);
        let logged = fs::read_to_string(&log).unwrap();
        assert_eq!(logged.lines().count(), 1);
        assert!(logged.contains("--orig-src 192.168.50.10"));
        assert!(logged.contains("--orig-port-dst 53"));
        assert!(logged.contains("--reply-dst 100.64.0.2"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn flush_conntrack_prefers_kernel_mapping_table() {
        use std::os::unix::fs::PermissionsExt;
        let _env_guard = util::TEST_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!(
            "asus-fullcone-nat1-map-test-{}-{}",
            std::process::id(),
            util::now_unix()
        ));
        let _ = fs::create_dir_all(&base);
        let log = base.join("deleted.log");
        let script = base.join("fake-conntrack.sh");
        let body = format!("#!/bin/sh\necho \"$@\" >> \"{}\"\nexit 0\n", log.display());
        fs::write(&script, body).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let maps = base.join("mappings");
        fs::write(
            &maps,
            "192.168.50.10 1234 203.0.113.7 53 40000 5\n192.168.50.11 1234 203.0.113.7 53 40001 5\n192.168.50.10 1234 192.168.50.20 53 40002 5\n",
        )
        .unwrap();
        std::env::set_var("ASUS_FULLCONE_NAT1_CONNTRACK", &script);
        std::env::set_var("ASUS_FULLCONE_NAT1_MAPPINGS_FILE", &maps);
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let n = flush_conntrack_scope(
            &cidrs,
            "192.168.50.1",
            ScopeMode::Whitelist,
            &["192.168.50.10".to_string()],
        );
        std::env::remove_var("ASUS_FULLCONE_NAT1_CONNTRACK");
        std::env::remove_var("ASUS_FULLCONE_NAT1_MAPPINGS_FILE");
        assert_eq!(n, 1);
        let logged = fs::read_to_string(&log).unwrap();
        assert_eq!(logged.lines().count(), 1);
        assert!(logged.contains("--orig-src 192.168.50.10"));
        assert!(logged.contains("--orig-dst 203.0.113.7"));
        assert!(logged.contains("--orig-port-src 1234"));
        assert!(logged.contains("--orig-port-dst 53"));
        assert!(!logged.contains("--reply-src"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn jump_detection() {
        assert!(line_jumps_to(
            "-A PREROUTING -i ppp0 -j ASUS_FULLCONE_NAT1_PRE",
            "PREROUTING",
            "ASUS_FULLCONE_NAT1_PRE"
        ));
        assert!(!line_jumps_to(
            "-A PREROUTING -i ppp0 -j VSERVER",
            "PREROUTING",
            "ASUS_FULLCONE_NAT1_PRE"
        ));
        assert!(line_is_our_rule(
            "-A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1"
        ));
        assert!(!line_is_our_rule("-A OTHER_FULLCONE -j ASUS_FULLCONE_NAT1"));
        assert!(line_is_our_rule(
            "-A NAT1_FC -s 192.168.1.0/24 -j FULLCONENAT"
        ));
        assert!(line_is_own_chain_jump(
            "-A POSTROUTING -j ASUS_FULLCONE_NAT1_FC"
        ));
        assert!(line_is_own_chain_jump(
            "-A PREROUTING -i ppp0 -j ASUS_FULLCONE_NAT1_PRE"
        ));
        assert!(!line_is_own_chain_jump("-A SWRT_FULLCONE -j FULLCONENAT"));
    }
}
