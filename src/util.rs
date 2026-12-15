use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub fn state_dir() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/jffs/fullcone"))
}

pub fn runtime_dir() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/asus-fullcone-nat1"))
}

pub fn scripts_dir() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_SCRIPTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/jffs/scripts"))
}

pub fn bin_path() -> PathBuf {
    state_dir().join("asus-fullcone-nat1")
}

pub fn config_path() -> PathBuf {
    state_dir().join("config.json")
}

pub fn upstream_cache_path() -> PathBuf {
    runtime_dir().join("upstream.json")
}

pub fn rule_error_path() -> PathBuf {
    runtime_dir().join("rule_error")
}

pub fn applied_sig_path() -> PathBuf {
    runtime_dir().join("applied.sig")
}

pub fn monitor_pid_path() -> PathBuf {
    runtime_dir().join("monitor.pid")
}

pub fn monitor_log_path() -> PathBuf {
    runtime_dir().join("monitor.log")
}

pub fn lock_path() -> PathBuf {
    runtime_dir().join("firewall.lock")
}

pub fn config_lock_path() -> PathBuf {
    runtime_dir().join("config.lock")
}

pub fn last_action_path() -> PathBuf {
    runtime_dir().join("last_action.json")
}

pub fn actions_log_path() -> PathBuf {
    runtime_dir().join("actions.log")
}

pub fn monitor_heartbeat_path() -> PathBuf {
    runtime_dir().join("monitor.heartbeat")
}

pub fn module_path() -> PathBuf {
    state_dir().join("xt_ASUS_FULLCONE_NAT1.ko")
}

pub fn module_abi_path() -> PathBuf {
    state_dir().join("xt_ASUS_FULLCONE_NAT1.abi")
}

#[cfg(test)]
pub static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn ensure_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path)
        .map_err(|e| format!("Failed to create directory {}: {}", path.display(), e))
}

pub fn read_to_string_trim(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

pub fn read_rule_error() -> String {
    read_to_string_trim(&rule_error_path()).unwrap_or_default()
}

pub fn write_rule_error(msg: &str) {
    let _ = ensure_dir(&runtime_dir());
    let path = rule_error_path();
    if msg.is_empty() {
        let _ = fs::remove_file(path);
    } else {
        let _ = fs::write(path, msg);
    }
}

pub fn write_atomic(path: &Path, data: &[u8], mode: Option<u32>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("Failed to write {}: {}", tmp.display(), e))?;
        f.write_all(data)
            .map_err(|e| format!("Failed to write {}: {}", tmp.display(), e))?;
        f.sync_all().ok();
    }
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = mode;
    fs::rename(&tmp, path).map_err(|e| format!("Failed to save {}: {}", path.display(), e))
}

pub fn is_executable_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(meta) => {
            if !meta.is_file() {
                return false;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                true
            }
        }
        Err(_) => false,
    }
}

pub fn find_program(name: &str, fallbacks: &[&str]) -> Option<String> {
    if name.contains('/') {
        let p = Path::new(name);
        return is_executable_file(p).then(|| name.to_string());
    }
    if let Ok(path_env) = env::var("PATH") {
        for dir in path_env.split(':') {
            if dir.is_empty() {
                continue;
            }
            let p = Path::new(dir).join(name);
            if is_executable_file(&p) {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    for fb in fallbacks {
        let p = Path::new(fb);
        if is_executable_file(p) {
            return Some((*fb).to_string());
        }
    }
    None
}

pub struct CmdOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub fn run_capture(program: &str, args: &[&str]) -> io::Result<CmdOutput> {
    run_capture_with_env(program, args, &[])
}

pub fn run_capture_with_env(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> io::Result<CmdOutput> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output()?;
    Ok(CmdOutput {
        success: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

pub fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").trim().to_string()
}

pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut buf = vec![0u8; len];
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        if io::Read::read_exact(&mut f, &mut buf).is_ok() {
            return buf;
        }
    }
    let mut seed = now_unix().wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (std::process::id() as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    for b in buf.iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *b = (seed & 0xff) as u8;
    }
    buf
}

pub fn parse_ipv4(s: &str) -> Option<u32> {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut value = 0u32;
    for p in parts {
        if p.is_empty() || p.len() > 3 || !p.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        if p.len() > 1 && p.starts_with('0') {
            return None;
        }
        let n: u32 = p.parse().ok()?;
        if n > 255 {
            return None;
        }
        value = (value << 8) | n;
    }
    Some(value)
}

pub fn ipv4_to_string(v: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        (v >> 24) & 0xff,
        (v >> 16) & 0xff,
        (v >> 8) & 0xff,
        v & 0xff
    )
}

pub fn parse_netmask(mask: &str) -> Option<u8> {
    let v = parse_ipv4(mask)?;
    let ones = v.count_ones() as u8;
    if ones == 0 {
        return Some(0);
    }
    let expected = !0u32 << (32 - ones);
    (v == expected).then_some(ones)
}

pub fn prefix_to_mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else if prefix >= 32 {
        u32::MAX
    } else {
        !0u32 << (32 - prefix)
    }
}

pub fn cidr_from_ip_mask(ip: &str, mask: &str) -> Option<String> {
    let ip_v = parse_ipv4(ip)?;
    let prefix = parse_netmask(mask)?;
    if prefix == 0 || prefix > 30 {
        return None;
    }
    let net = ip_v & prefix_to_mask(prefix);
    Some(format!("{}/{}", ipv4_to_string(net), prefix))
}

pub fn parse_cidr(cidr: &str) -> Option<(u32, u8)> {
    let (ip, prefix) = cidr.trim().split_once('/')?;
    let ip_v = parse_ipv4(ip)?;
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    Some((ip_v & prefix_to_mask(prefix), prefix))
}

pub fn cidr_contains(cidr: &str, ip: &str) -> bool {
    let Some((net, prefix)) = parse_cidr(cidr) else {
        return false;
    };
    let Some(ip_v) = parse_ipv4(ip) else {
        return false;
    };
    let mask = prefix_to_mask(prefix);
    ip_v & mask == net
}

pub fn cidr_contains_any(cidrs: &[String], ip: &str) -> bool {
    if cidrs.is_empty() {
        return false;
    }
    cidrs.iter().any(|cidr| cidr_contains(cidr, ip))
}

pub fn is_private_ipv4(v: u32) -> bool {
    let a = (v >> 24) & 0xff;
    let b = (v >> 16) & 0xff;
    if a == 10 || a == 127 || a == 0 {
        return true;
    }
    if a == 172 && (16..=31).contains(&b) {
        return true;
    }
    if a == 192 && b == 168 {
        return true;
    }
    if a == 100 && (64..=127).contains(&b) {
        return true;
    }
    if a == 169 && b == 254 {
        return true;
    }
    false
}

pub fn is_private_ip_str(ip: &str) -> bool {
    parse_ipv4(ip).map(is_private_ipv4).unwrap_or(false)
}

pub fn is_cgnat_ipv4(v: u32) -> bool {
    let a = (v >> 24) & 0xff;
    let b = (v >> 16) & 0xff;
    a == 100 && (64..=127).contains(&b)
}

pub fn is_cgnat_ip_str(ip: &str) -> bool {
    parse_ipv4(ip).map(is_cgnat_ipv4).unwrap_or(false)
}

pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn fnv1a64_hex(data: &[u8]) -> String {
    format!("{:016x}", fnv1a64(data))
}

pub fn kernel_release() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn kernel_config_fnv() -> Option<String> {
    if let Some(path) = env::var_os("ASUS_FULLCONE_NAT1_KCONFIG_FILE") {
        let data = fs::read(path).ok()?;
        return Some(fnv1a64_hex(&data));
    }
    if !Path::new("/proc/config.gz").exists() {
        return None;
    }
    let zcat = find_program("zcat", &["/bin/zcat", "/usr/bin/zcat"])?;
    let out = run_capture(&zcat, &["/proc/config.gz"]).ok()?;
    if !out.success {
        return None;
    }
    Some(fnv1a64_hex(out.stdout.as_bytes()))
}

pub fn kernel_config_fnv_cached() -> Option<String> {
    static CACHE: OnceLock<Option<String>> = OnceLock::new();
    CACHE.get_or_init(kernel_config_fnv).clone()
}

pub fn kernel_version_fnv() -> Option<String> {
    if let Some(path) = env::var_os("ASUS_FULLCONE_NAT1_KVERSION_FILE") {
        let data = fs::read(path).ok()?;
        return Some(fnv1a64_hex(&data));
    }
    let data = fs::read("/proc/version").ok()?;
    Some(fnv1a64_hex(&data))
}

pub fn kernel_version_fnv_cached() -> Option<String> {
    static CACHE: OnceLock<Option<String>> = OnceLock::new();
    CACHE.get_or_init(kernel_version_fnv).clone()
}

pub fn append_rotating_line(path: &Path, line: &str, max_bytes: u64) {
    if let Some(parent) = path.parent() {
        let _ = ensure_dir(parent);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let old = path.with_extension("old");
            let _ = fs::rename(path, old);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", line);
    }
}

pub fn rotate_if_large(path: &Path, max_bytes: u64) {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= max_bytes {
            let old = path.with_extension("old");
            let _ = fs::rename(path, old);
        }
    }
}

pub fn normalize_mac(s: &str) -> Option<String> {
    let cleaned: String = s
        .trim()
        .chars()
        .filter(|c| *c != ':' && *c != '-' && *c != '.')
        .collect::<String>()
        .to_ascii_lowercase();
    if cleaned.len() != 12 || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = String::with_capacity(17);
    for (i, ch) in cleaned.chars().enumerate() {
        if i > 0 && i % 2 == 0 {
            out.push(':');
        }
        out.push(ch);
    }
    Some(out)
}

pub struct FileLock {
    path: PathBuf,
}

impl FileLock {
    pub fn acquire(path: &Path, timeout: Duration) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            ensure_dir(parent)?;
        }
        let start = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut f) => {
                    let _ = write!(f, "{} {}", std::process::id(), now_unix());
                    return Ok(FileLock {
                        path: path.to_path_buf(),
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if is_stale_lock(path, 15) {
                        let _ = fs::remove_file(path);
                        continue;
                    }
                    if start.elapsed() >= timeout {
                        return Err("Timed out waiting for rule lock; try again later".to_string());
                    }
                    thread::sleep(Duration::from_millis(40));
                }
                Err(e) => {
                    return Err(format!(
                        "Failed to create lock file {}: {}",
                        path.display(),
                        e
                    ))
                }
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn is_stale_lock(path: &Path, max_age_secs: u64) -> bool {
    match fs::metadata(path).and_then(|m| m.modified()) {
        Ok(mtime) => SystemTime::now()
            .duration_since(mtime)
            .map(|d| d.as_secs() > max_age_secs)
            .unwrap_or(false),
        Err(_) => false,
    }
}

pub fn parse_default_route_dev(line: &str) -> Option<String> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let pos = toks.iter().position(|t| *t == "dev")?;
    toks.get(pos + 1).map(|s| (*s).to_string())
}

pub fn parse_ip_addr_line(line: &str) -> Option<(String, String, u8)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let pos = toks.iter().position(|t| *t == "inet")?;
    if pos == 0 {
        return None;
    }
    let iface = toks[pos - 1].trim_end_matches(':').split('@').next()?;
    let (ip, prefix) = toks.get(pos + 1)?.split_once('/')?;
    parse_ipv4(ip)?;
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    Some((iface.to_string(), ip.to_string(), prefix))
}

pub fn parse_inet6_from_ip_line(line: &str) -> Option<(String, u8)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let pos = toks.iter().position(|t| *t == "inet6")?;
    let addr = toks.get(pos + 1)?;
    let (ip, prefix) = addr.split_once('/')?;
    if ip.is_empty() || !ip.contains(':') {
        return None;
    }
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > 128 {
        return None;
    }
    Some((ip.to_string(), prefix))
}

pub fn parse_inet_from_ip_line(line: &str) -> Option<(String, u8)> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let pos = toks.iter().position(|t| *t == "inet")?;
    let addr = toks.get(pos + 1)?;
    let (ip, prefix) = addr.split_once('/')?;
    parse_ipv4(ip)?;
    let prefix: u8 = prefix.parse().ok()?;
    if prefix > 32 {
        return None;
    }
    Some((ip.to_string(), prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_roundtrip() {
        let v = parse_ipv4("192.168.50.1").unwrap();
        assert_eq!(ipv4_to_string(v), "192.168.50.1");
        assert!(parse_ipv4("256.1.1.1").is_none());
        assert!(parse_ipv4("01.1.1.1").is_none());
    }

    #[test]
    fn cidr_helpers() {
        assert_eq!(parse_netmask("255.255.255.0"), Some(24));
        assert_eq!(
            cidr_from_ip_mask("192.168.50.1", "255.255.255.0").as_deref(),
            Some("192.168.50.0/24")
        );
        assert!(cidr_contains("192.168.50.0/24", "192.168.50.150"));
        assert!(!cidr_contains("192.168.50.0/24", "192.168.51.46"));
    }

    #[test]
    fn mac_and_private() {
        assert_eq!(
            normalize_mac("AA-BB-CC-DD-EE-FF").as_deref(),
            Some("aa:bb:cc:dd:ee:ff")
        );
        assert!(normalize_mac("nope").is_none());
        assert!(is_private_ip_str("100.64.0.2"));
        assert!(!is_private_ip_str("1.1.1.1"));
        assert!(is_cgnat_ip_str("100.64.0.2"));
        assert!(!is_cgnat_ip_str("192.168.1.1"));
    }

    #[test]
    fn fnv_hash_stable() {
        assert_eq!(fnv1a64_hex(b""), "cbf29ce484222325");
        assert_eq!(fnv1a64_hex(b"hello"), "a430d84680aabd0b");
    }

    #[test]
    fn parse_inet6_line() {
        assert_eq!(
            parse_inet6_from_ip_line(
                "2: ppp0    inet6 2409:8a4c:a05:1938::1/64 scope global dynamic"
            ),
            Some(("2409:8a4c:a05:1938::1".to_string(), 64))
        );
        assert_eq!(parse_inet6_from_ip_line("inet 192.168.1.1/24"), None);
    }

    #[test]
    fn ip_command_parsers() {
        assert_eq!(
            parse_default_route_dev("default via 100.64.0.1 dev ppp0 proto static").as_deref(),
            Some("ppp0")
        );
        assert_eq!(
            parse_inet_from_ip_line(
                "27: br0    inet 192.168.50.1/24 brd 192.168.50.255 scope global br0"
            ),
            Some(("192.168.50.1".to_string(), 24))
        );
    }
}
