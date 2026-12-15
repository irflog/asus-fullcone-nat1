use serde::Serialize;
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::firewall;
use crate::util;

const NVRAM_FALLBACKS: &[&str] = &[
    "/usr/sbin/nvram",
    "/usr/bin/nvram",
    "/sbin/nvram",
    "/bin/nvram",
];
const IP_FALLBACKS: &[&str] = &["/sbin/ip", "/usr/sbin/ip", "/usr/bin/ip", "/bin/ip"];
const UNAME_FALLBACKS: &[&str] = &["/bin/uname", "/usr/bin/uname"];

pub fn nvram_get(key: &str) -> String {
    let Some(prog) = util::find_program("nvram", NVRAM_FALLBACKS) else {
        return String::new();
    };
    match util::run_capture(&prog, &["get", key]) {
        Ok(out) if out.success => util::first_line(&out.stdout),
        _ => String::new(),
    }
}

pub fn ip_cmd(args: &[&str]) -> Option<String> {
    let prog = util::find_program("ip", IP_FALLBACKS)?;
    let out = util::run_capture(&prog, args).ok()?;
    out.success.then_some(out.stdout)
}

fn uname_flag(flag: &str) -> String {
    if let Some(prog) = util::find_program("uname", UNAME_FALLBACKS) {
        if let Ok(out) = util::run_capture(&prog, &[flag]) {
            if out.success {
                let s = util::first_line(&out.stdout);
                if !s.is_empty() {
                    return s;
                }
            }
        }
    }
    match flag {
        "-r" => fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_default(),
        "-m" => std::env::consts::ARCH.to_string(),
        _ => String::new(),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DeviceInfo {
    pub model: String,
    pub product: String,
    pub firmware: String,
    pub fw_type: String,
    pub kernel: String,
    pub arch: String,
    pub platform: String,
    pub supported: bool,
    pub mechanism: String,
    pub iptables_version: String,
}

fn firmware_version() -> String {
    let firmver = nvram_get("firmver");
    let buildno = nvram_get("buildno");
    let extendno = nvram_get("extendno");
    if firmver.is_empty() && buildno.is_empty() {
        return String::new();
    }
    let mut s = String::new();
    if !firmver.is_empty() {
        s.push_str(&firmver);
    }
    if !buildno.is_empty() {
        if !s.is_empty() {
            s.push('.');
        }
        s.push_str(&buildno);
        s.push('_');
        if extendno.is_empty() {
            s.push('0');
        } else {
            s.push_str(&extendno);
        }
    }
    s
}

fn detect_fw_type() -> String {
    let third = nvram_get("3rd-party").to_ascii_lowercase();
    if third.contains("merlin") {
        return "Asuswrt-Merlin".to_string();
    }
    if let Ok(version) = fs::read_to_string("/proc/version") {
        if version.to_ascii_lowercase().contains("merlin") {
            return "Asuswrt-Merlin".to_string();
        }
    }
    if third.contains("koolshare") {
        return "Asuswrt (koolshare)".to_string();
    }
    if third.contains("swrt") {
        return "Asuswrt (SWRT)".to_string();
    }
    "Asuswrt".to_string()
}

struct DeviceStatic {
    model: String,
    product: String,
    firmware: String,
    fw_type: String,
    kernel: String,
    arch: String,
    iptables_version: String,
}

fn device_static() -> &'static DeviceStatic {
    static CACHE: OnceLock<DeviceStatic> = OnceLock::new();
    CACHE.get_or_init(|| {
        let product = {
            let p = nvram_get("productid");
            if p.is_empty() {
                nvram_get("model")
            } else {
                p
            }
        };
        let odmpid = nvram_get("odmpid");
        let model = if !odmpid.is_empty() {
            odmpid
        } else if !product.is_empty() {
            product.clone()
        } else {
            nvram_get("model")
        };
        DeviceStatic {
            model,
            product,
            firmware: firmware_version(),
            fw_type: detect_fw_type(),
            kernel: uname_flag("-r"),
            arch: uname_flag("-m"),
            iptables_version: firewall::version(),
        }
    })
}

pub fn detect_device() -> DeviceInfo {
    let st = device_static();
    let supported = firewall::supports_fullcone();
    let platform = if supported {
        format!(
            "{} ({}) · ASUS_FULLCONE_NAT1 kernel acceleration",
            st.kernel, st.arch
        )
    } else {
        format!(
            "{} ({}) · missing ASUS_FULLCONE_NAT1 acceleration component",
            st.kernel, st.arch
        )
    };
    DeviceInfo {
        model: st.model.clone(),
        product: st.product.clone(),
        firmware: st.firmware.clone(),
        fw_type: st.fw_type.clone(),
        kernel: st.kernel.clone(),
        arch: st.arch.clone(),
        platform,
        supported,
        mechanism: if supported {
            "asus_fullcone_nat1".to_string()
        } else {
            String::new()
        },
        iptables_version: st.iptables_version.clone(),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct WanInfo {
    pub iface: String,
    pub ip: String,
    pub protocol: String,
    pub private: bool,
    pub cgnat: bool,
    pub dual_wan: bool,
    pub ipv6_addr: String,
    pub ipv6_prefix: u8,
    pub description: String,
}

fn push_nonempty(v: &mut Vec<String>, value: String) {
    if !value.is_empty() && !v.contains(&value) {
        v.push(value);
    }
}

fn global_ipv6(iface: &str) -> (String, u8) {
    let out =
        ip_cmd(&["-6", "-o", "addr", "show", "dev", iface, "scope", "global"]).unwrap_or_default();
    out.lines()
        .find_map(util::parse_inet6_from_ip_line)
        .unwrap_or_default()
}

fn wan_candidates(unit: u8, proto: &str, out: &mut Vec<String>) {
    if proto == "pppoe" {
        push_nonempty(out, nvram_get(&format!("wan{}_pppoe_ifname", unit)));
        push_nonempty(out, nvram_get(&format!("wan{}_gw_ifname", unit)));
    } else {
        push_nonempty(out, nvram_get(&format!("wan{}_gw_ifname", unit)));
        push_nonempty(out, nvram_get(&format!("wan{}_ifname", unit)));
    }
}

pub fn wan_info() -> Result<WanInfo, String> {
    let dual_nv = nvram_get("wans_dualwan");
    let dual_toks: Vec<&str> = dual_nv.split_whitespace().collect();
    let dual_wan = dual_toks.len() >= 2 && !matches!(dual_toks[1], "none" | "");
    let units: Vec<u8> = if dual_wan { vec![0, 1] } else { vec![0] };

    let mut choices: Vec<(u8, String, Vec<String>)> = Vec::new();
    for unit in units {
        let proto = nvram_get(&format!("wan{}_proto", unit)).to_ascii_lowercase();
        if proto.is_empty() || proto == "none" {
            continue;
        }
        if nvram_get(&format!("wan{}_enable", unit)) == "0" {
            continue;
        }
        let mut candidates = Vec::new();
        wan_candidates(unit, &proto, &mut candidates);
        if candidates.is_empty() {
            if proto == "pppoe" {
                candidates.push("ppp0".to_string());
            } else {
                candidates.push(format!("eth{}", unit + 1));
            }
        }
        choices.push((unit, proto, candidates));
    }
    if choices.is_empty() {
        return Err("Primary WAN is disabled or not configured".to_string());
    }

    let route = ip_cmd(&["-4", "route", "show", "default"]).unwrap_or_default();
    let primary_dev = route
        .lines()
        .filter_map(util::parse_default_route_dev)
        .next()
        .ok_or_else(|| "Primary WAN is not ready (no default route)".to_string())?;
    let (unit, proto, _candidates) = choices
        .iter()
        .find(|(_, _, c)| c.contains(&primary_dev))
        .cloned()
        .ok_or_else(|| {
            format!(
                "Primary WAN is not ready, or the current default egress {} is not part of the WAN configuration (candidates: {})",
                primary_dev,
                choices
                    .iter()
                    .flat_map(|(_, _, c)| c.iter())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })?;
    let active_unit = unit;

    let iface = primary_dev;
    let addr_out =
        ip_cmd(&["-4", "-o", "addr", "show", "dev", &iface, "scope", "global"]).unwrap_or_default();
    let mut ip = addr_out
        .lines()
        .find_map(|l| util::parse_inet_from_ip_line(l).map(|(ip, _)| ip));
    if ip.is_none() {
        let nv = nvram_get(&format!("wan{}_ipaddr", active_unit));
        if util::parse_ipv4(&nv).is_some() {
            ip = Some(nv);
        }
    }
    let ip = ip.ok_or_else(|| "WAN has not obtained an IPv4 address yet".to_string())?;
    if ip == "0.0.0.0" {
        return Err("WAN has not obtained an IPv4 address yet".to_string());
    }

    let private = util::is_private_ip_str(&ip);
    let cgnat = util::is_cgnat_ip_str(&ip);
    let (ipv6_addr, ipv6_prefix) = global_ipv6(&iface);
    let kind = if private {
        "private IPv4"
    } else {
        "public IPv4"
    };
    let description = format!("{} {} ({})", iface, ip, kind);
    Ok(WanInfo {
        iface,
        ip,
        protocol: proto.to_ascii_uppercase(),
        private,
        cgnat,
        dual_wan,
        ipv6_addr,
        ipv6_prefix,
        description,
    })
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct LanInfo {
    pub iface: String,
    pub ip: String,
    pub prefix: u8,
    pub cidr: String,
    pub ipv6_addr: String,
    pub ipv6_prefix: u8,
}

pub fn lan_info() -> Result<LanInfo, String> {
    let iface = {
        let v = nvram_get("lan_ifname");
        if v.is_empty() {
            "br0".to_string()
        } else {
            v
        }
    };
    let nv_ip = nvram_get("lan_ipaddr");
    let nv_mask = nvram_get("lan_netmask");
    if let (Some(prefix), Some(cidr)) = (
        util::parse_netmask(&nv_mask),
        util::cidr_from_ip_mask(&nv_ip, &nv_mask),
    ) {
        let (ipv6_addr, ipv6_prefix) = global_ipv6(&iface);
        return Ok(LanInfo {
            iface,
            ip: nv_ip,
            prefix,
            cidr,
            ipv6_addr,
            ipv6_prefix,
        });
    }
    let out = ip_cmd(&["-4", "-o", "addr", "show", "dev", &iface]).unwrap_or_default();
    if let Some((ip, prefix)) = out.lines().find_map(util::parse_inet_from_ip_line) {
        if prefix > 0 && prefix <= 30 {
            if let Some(ip_v) = util::parse_ipv4(&ip) {
                let net = ip_v & util::prefix_to_mask(prefix);
                let (ipv6_addr, ipv6_prefix) = global_ipv6(&iface);
                return Ok(LanInfo {
                    iface,
                    ip,
                    prefix,
                    cidr: format!("{}/{}", util::ipv4_to_string(net), prefix),
                    ipv6_addr,
                    ipv6_prefix,
                });
            }
        }
    }
    Err("Unable to determine the primary LAN subnet".to_string())
}

#[derive(Serialize, Clone, Debug)]
pub struct ExtraLanCandidate {
    pub iface: String,
    pub cidr: String,
    pub ip: String,
}

pub fn extra_lan_candidates(primary: Option<&LanInfo>) -> Vec<ExtraLanCandidate> {
    let out = ip_cmd(&["-4", "-o", "addr", "show", "scope", "global"]).unwrap_or_default();
    let mut list: Vec<ExtraLanCandidate> = Vec::new();
    for line in out.lines() {
        let Some((iface, ip, prefix)) = util::parse_ip_addr_line(line) else {
            continue;
        };
        if let Some(p) = primary {
            if iface == p.iface {
                continue;
            }
        }
        let is_bridge = iface.starts_with("br")
            || std::path::Path::new("/sys/class/net")
                .join(&iface)
                .join("bridge")
                .exists();
        if !is_bridge {
            continue;
        }
        let Some(ip_v) = util::parse_ipv4(&ip) else {
            continue;
        };
        if !util::is_private_ipv4(ip_v) || util::is_cgnat_ipv4(ip_v) {
            continue;
        }
        let net = ip_v & util::prefix_to_mask(prefix);
        let cidr = format!("{}/{}", util::ipv4_to_string(net), prefix);
        if let Some(p) = primary {
            if cidr == p.cidr {
                continue;
            }
        }
        if list.iter().any(|e| e.cidr == cidr) {
            continue;
        }
        list.push(ExtraLanCandidate { iface, cidr, ip });
    }
    list
}

pub fn validate_topology() -> Result<(WanInfo, LanInfo), String> {
    let wan = wan_info()?;
    let lan = lan_info()?;
    if util::cidr_contains(&lan.cidr, &wan.ip) {
        return Err("Primary LAN subnet overlaps the WAN subnet; cannot apply rules".to_string());
    }
    Ok((wan, lan))
}

#[derive(Serialize, Clone, Debug)]
pub struct Client {
    pub name: String,
    pub ip: String,
    pub mac: String,
    pub online: bool,
}

fn arp_path() -> PathBuf {
    env::var_os("ASUS_FULLCONE_NAT1_ARP_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/proc/net/arp"))
}

fn lease_files() -> Vec<PathBuf> {
    if let Some(v) = env::var_os("ASUS_FULLCONE_NAT1_LEASES_FILE") {
        return vec![PathBuf::from(v)];
    }
    [
        "/var/lib/misc/dnsmasq.leases",
        "/tmp/dhcp.leases",
        "/jffs/dhcp.leases",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

struct ArpEntry {
    ip: String,
    online: bool,
}

fn read_arp(iface_filter: Option<&str>) -> BTreeMap<String, ArpEntry> {
    let mut out = BTreeMap::new();
    let Ok(text) = fs::read_to_string(arp_path()) else {
        return out;
    };
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        let ip = cols[0];
        let flags = u32::from_str_radix(cols[2].trim_start_matches("0x"), 16).unwrap_or(0);
        let Some(mac) = util::normalize_mac(cols[3]) else {
            continue;
        };
        if util::parse_ipv4(ip).is_none() {
            continue;
        }
        let device = cols[5];
        if let Some(want) = iface_filter {
            if !want.is_empty() && device != want {
                continue;
            }
        }
        let online = flags & 0x2 != 0;
        let replace = match out.get(&mac) {
            Some(existing) => online && !existing.online,
            None => true,
        };
        if replace {
            out.insert(
                mac,
                ArpEntry {
                    ip: ip.to_string(),
                    online,
                },
            );
        }
    }
    out
}

fn read_leases() -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    for path in lease_files() {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 {
                continue;
            }
            if cols[0].parse::<i64>().is_err() {
                continue;
            }
            let Some(mac) = util::normalize_mac(cols[1]) else {
                continue;
            };
            let ip = cols[2];
            if util::parse_ipv4(ip).is_none() {
                continue;
            }
            let hostname = if cols[3] == "*" { "" } else { cols[3] };
            out.insert(mac, (ip.to_string(), hostname.to_string()));
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

pub fn clients_for(lan: Option<&LanInfo>, extra_cidrs: &[String]) -> Vec<Client> {
    let iface_filter = if extra_cidrs.is_empty() {
        lan.map(|l| l.iface.as_str())
    } else {
        None
    };
    let arp = read_arp(iface_filter);
    let leases = read_leases();
    let mut macs: Vec<String> = Vec::new();
    for m in leases.keys().chain(arp.keys()) {
        if !macs.contains(m) {
            macs.push(m.clone());
        }
    }
    let mut list: Vec<Client> = Vec::new();
    for mac in macs {
        let lease = leases.get(&mac);
        let arp_entry = arp.get(&mac);
        let (ip, online) = match (arp_entry, lease) {
            (Some(a), Some(l)) => {
                let ip = if a.online { a.ip.clone() } else { l.0.clone() };
                (ip, a.online)
            }
            (Some(a), None) => (a.ip.clone(), a.online),
            (None, Some(l)) => (l.0.clone(), false),
            (None, None) => continue,
        };
        if util::parse_ipv4(&ip).is_none() {
            continue;
        }
        let in_primary = lan
            .map(|l| util::cidr_contains(&l.cidr, &ip))
            .unwrap_or(true);
        let in_extra = extra_cidrs
            .iter()
            .any(|cidr| util::cidr_contains(cidr, &ip));
        if !in_primary && !in_extra {
            continue;
        }
        let name = lease.map(|l| l.1.clone()).unwrap_or_default();
        list.push(Client {
            name,
            ip,
            mac,
            online,
        });
    }
    list.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.ip.cmp(&b.ip))
    });
    list
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ResolvedScope {
    pub ips: Vec<String>,
    pub resolved_count: usize,
    pub online_count: usize,
}

pub fn resolve_scope(
    devices: &[String],
    clients: &[Client],
    lan_cidrs: &[String],
    router_ip: &str,
) -> ResolvedScope {
    let mut ips: Vec<String> = Vec::new();
    let mut online_ips: Vec<String> = Vec::new();
    for raw in devices {
        let v = raw.trim().to_ascii_lowercase();
        if v.is_empty() {
            continue;
        }
        let ip = if util::parse_ipv4(&v).is_some() {
            Some(v.clone())
        } else if let Some(mac) = util::normalize_mac(&v) {
            clients.iter().find(|c| c.mac == mac).map(|c| c.ip.clone())
        } else {
            None
        };
        let Some(ip) = ip else { continue };
        if !util::cidr_contains_any(lan_cidrs, &ip) {
            continue;
        }
        if ip == router_ip {
            continue;
        }
        if !ips.contains(&ip) {
            ips.push(ip.clone());
            if clients.iter().any(|c| c.online && c.ip == ip) {
                online_ips.push(ip);
            }
        }
    }
    ResolvedScope {
        resolved_count: ips.len(),
        online_count: online_ips.len(),
        ips,
    }
}

pub fn is_root() -> bool {
    #[cfg(unix)]
    {
        if let Ok(text) = fs::read_to_string("/proc/self/status") {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("Uid:") {
                    let uid = rest.split_whitespace().next().unwrap_or("");
                    return uid == "0";
                }
            }
        }
        if let Some(prog) = util::find_program("id", &["/usr/bin/id", "/bin/id"]) {
            if let Ok(out) = util::run_capture(&prog, &["-u"]) {
                return util::first_line(&out.stdout) == "0";
            }
        }
        false
    }
    #[cfg(not(unix))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(name: &str, ip: &str, mac: &str, online: bool) -> Client {
        Client {
            name: name.to_string(),
            ip: ip.to_string(),
            mac: mac.to_string(),
            online,
        }
    }

    #[test]
    fn resolve_scope_skips_router_and_outside_lan() {
        let clients = vec![
            client("laptop", "192.168.50.10", "aa:bb:cc:dd:ee:01", true),
            client("phone", "192.168.50.11", "aa:bb:cc:dd:ee:02", false),
        ];
        let devices = vec![
            "192.168.50.1".to_string(),
            "192.168.50.10".to_string(),
            "AA:BB:CC:DD:EE:02".to_string(),
            "10.0.0.5".to_string(),
            "bogus".to_string(),
        ];
        let cidrs = vec!["192.168.50.0/24".to_string()];
        let resolved = resolve_scope(&devices, &clients, &cidrs, "192.168.50.1");
        assert_eq!(resolved.ips, vec!["192.168.50.10", "192.168.50.11"]);
        assert_eq!(resolved.resolved_count, 2);
        assert_eq!(resolved.online_count, 1);
    }
}
