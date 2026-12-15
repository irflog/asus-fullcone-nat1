use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Duration;

use crate::util;

const MAGIC_COOKIE: u32 = 0x2112_A442;
const MAGIC_BYTES: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
const BINDING_REQUEST: u16 = 0x0001;
const BINDING_SUCCESS: u16 = 0x0101;
const ATTR_MAPPED_ADDRESS: u16 = 0x0001;
const ATTR_XOR_MAPPED_ADDRESS: u16 = 0x0020;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct UpstreamNat {
    pub checked: bool,
    pub code: String,
    pub open: bool,
    pub restricted: bool,
    pub summary: String,
    #[serde(default)]
    pub checked_at: u64,
    #[serde(default)]
    pub samples: usize,
    #[serde(default)]
    pub servers_tried: usize,
    #[serde(default)]
    pub mapped_ip: String,
    #[serde(default)]
    pub mapped_port: u16,
    #[serde(default)]
    pub same_as_wan: bool,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub summary_en: String,
}

impl Default for UpstreamNat {
    fn default() -> Self {
        UpstreamNat {
            checked: false,
            code: String::new(),
            open: false,
            restricted: false,
            summary: "Waiting for probe".to_string(),
            checked_at: 0,
            samples: 0,
            servers_tried: 0,
            mapped_ip: String::new(),
            mapped_port: 0,
            same_as_wan: false,
            hint: String::new(),
            summary_en: "Waiting for probe".to_string(),
        }
    }
}

pub fn load_cached() -> UpstreamNat {
    let path = util::upstream_cache_path();
    util::read_to_string_trim(&path)
        .and_then(|s| serde_json::from_str::<UpstreamNat>(&s).ok())
        .unwrap_or_default()
}

pub fn save_cached(v: &UpstreamNat) {
    if let Ok(data) = serde_json::to_vec(v) {
        let _ = util::write_atomic(&util::upstream_cache_path(), &data, Some(0o644));
    }
}

fn parse_host_port(s: &str) -> (String, u16) {
    let s = s.trim();
    if let Some((host, port)) = s.rsplit_once(':') {
        if let Ok(p) = port.parse::<u16>() {
            if !host.is_empty() && !host.contains(':') {
                return (host.to_string(), p);
            }
        }
    }
    (s.to_string(), 3478)
}

fn resolve_server(s: &str) -> Option<SocketAddr> {
    let (host, port) = parse_host_port(s);
    let mut addrs = (host.as_str(), port).to_socket_addrs().ok()?;
    let mut fallback = None;
    for a in addrs.by_ref() {
        if a.is_ipv4() {
            return Some(a);
        }
        if fallback.is_none() {
            fallback = Some(a);
        }
    }
    fallback
}

fn build_request(txid: &[u8; 12]) -> [u8; 20] {
    let mut buf = [0u8; 20];
    buf[0..2].copy_from_slice(&BINDING_REQUEST.to_be_bytes());
    buf[2..4].copy_from_slice(&0u16.to_be_bytes());
    buf[4..8].copy_from_slice(&MAGIC_BYTES);
    buf[8..20].copy_from_slice(txid);
    buf
}

fn parse_mapped_body(body: &[u8], xor: bool) -> Option<(String, u16)> {
    if body.len() < 8 {
        return None;
    }
    let family = body[1];
    if family != 0x01 {
        return None;
    }
    let mut port = u16::from_be_bytes([body[2], body[3]]);
    let mut ip = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
    if xor {
        port ^= (MAGIC_COOKIE >> 16) as u16;
        ip ^= MAGIC_COOKIE;
    }
    Some((util::ipv4_to_string(ip), port))
}

fn parse_response(buf: &[u8], txid: &[u8; 12]) -> Option<(String, u16)> {
    if buf.len() < 20 {
        return None;
    }
    if u16::from_be_bytes([buf[0], buf[1]]) != BINDING_SUCCESS {
        return None;
    }
    let attr_len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    if u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) != MAGIC_COOKIE {
        return None;
    }
    if &buf[8..20] != txid {
        return None;
    }
    let end = buf.len().min(20 + attr_len);
    let mut off = 20usize;
    while off + 4 <= end {
        let atype = u16::from_be_bytes([buf[off], buf[off + 1]]);
        let alen = u16::from_be_bytes([buf[off + 2], buf[off + 3]]) as usize;
        let vstart = off + 4;
        if vstart + alen > end {
            break;
        }
        let body = &buf[vstart..vstart + alen];
        match atype {
            ATTR_XOR_MAPPED_ADDRESS => {
                if let Some(v) = parse_mapped_body(body, true) {
                    return Some(v);
                }
            }
            ATTR_MAPPED_ADDRESS => {
                if let Some(v) = parse_mapped_body(body, false) {
                    return Some(v);
                }
            }
            _ => {}
        }
        off = vstart + ((alen + 3) & !3);
    }
    None
}

struct PendingQuery {
    txid: [u8; 12],
    addr: SocketAddr,
}

fn stun_timeout_ms() -> u64 {
    std::env::var("ASUS_FULLCONE_NAT1_STUN_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1500)
        .clamp(200, 5000)
}

fn query_servers(socket: &UdpSocket, servers: &[String]) -> (Vec<(String, u16)>, usize) {
    let mut pending: Vec<PendingQuery> = Vec::new();
    let mut tried = 0usize;
    for server in servers.iter().take(6) {
        let Some(addr) = resolve_server(server) else {
            continue;
        };
        tried += 1;
        let bytes = util::random_bytes(12);
        let mut txid = [0u8; 12];
        txid.copy_from_slice(&bytes);
        let req = build_request(&txid);
        if socket.send_to(&req, addr).is_ok() {
            pending.push(PendingQuery { txid, addr });
        }
        if pending.len() >= 6 {
            break;
        }
    }
    if pending.is_empty() {
        return (Vec::new(), tried);
    }

    let deadline = std::time::Instant::now() + Duration::from_millis(stun_timeout_ms());
    let mut responded = vec![false; pending.len()];
    let mut results: Vec<(String, u16)> = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        if results.len() >= 3 || responded.iter().all(|v| *v) {
            break;
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let _ = socket.set_read_timeout(Some(remaining.min(Duration::from_millis(200))));
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => {
                for (idx, p) in pending.iter().enumerate() {
                    if responded[idx] || from.ip() != p.addr.ip() {
                        continue;
                    }
                    if let Some(v) = parse_response(&buf[..n], &p.txid) {
                        responded[idx] = true;
                        results.push(v);
                        break;
                    }
                }
            }
            Err(e) => {
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) {
                    continue;
                }
                break;
            }
        }
    }
    (results, tried)
}

fn classify(results: &[(String, u16)], wan_ip: &str, tried: usize) -> UpstreamNat {
    let now = util::now_unix();
    if results.is_empty() {
        return UpstreamNat {
            checked: true,
            code: "UNKNOWN".into(),
            summary: format!(
                "Upstream NAT probe failed (no response from {} STUN servers)",
                tried
            ),
            summary_en: format!(
                "Upstream NAT probe failed (no response from {} STUN servers)",
                tried
            ),
            checked_at: now,
            servers_tried: tried,
            hint:
                "Check that the WAN can reach external UDP 3478/19302, or change the STUN servers"
                    .into(),
            ..Default::default()
        };
    }
    let (mapped_ip, mapped_port) = results[0].clone();
    let same_as_wan =
        !wan_ip.is_empty() && util::parse_ipv4(wan_ip) == util::parse_ipv4(&mapped_ip);
    let all_same = results.iter().all(|v| *v == results[0]);
    if same_as_wan {
        return UpstreamNat {
            checked: true,
            code: "PUBLIC".into(),
            summary: "WAN has a public IPv4 address; no upstream NAT".into(),
            summary_en: "WAN has a public IPv4 address; no upstream NAT".into(),
            checked_at: now,
            samples: results.len(),
            servers_tried: tried,
            mapped_ip,
            mapped_port,
            same_as_wan,
            hint: "Port-forward TCP/UDP services on the router, or use public IPv6".into(),
            ..Default::default()
        };
    }
    if results.len() == 1 {
        return UpstreamNat {
            checked: true,
            code: "NAT".into(),
            summary:
                "Upstream NAT detected (only one STUN response; cannot classify symmetric/cone)"
                    .into(),
            summary_en:
                "Upstream NAT detected (only one STUN response; cannot classify symmetric/cone)"
                    .into(),
            checked_at: now,
            samples: 1,
            servers_tried: tried,
            mapped_ip: mapped_ip.clone(),
            mapped_port,
            same_as_wan,
            hint: "Add more STUN servers or re-test to improve accuracy".into(),
            ..Default::default()
        };
    }
    if all_same {
        return UpstreamNat {
            checked: true,
            code: "NAT1-3".into(),
            open: true,
            summary: format!(
                "Upstream cone NAT ({} samples all mapped to {}:{}; NAT1/2/3 not distinguished)",
                results.len(),
                mapped_ip,
                mapped_port
            ),
            summary_en: format!(
                "Upstream cone NAT ({} samples all mapped to {}:{}; NAT1/2/3 not distinguished)",
                results.len(),
                mapped_ip,
                mapped_port
            ),
            checked_at: now,
            samples: results.len(),
            servers_tried: tried,
            mapped_ip,
            mapped_port,
            same_as_wan,
            hint: "NAT1 improves UDP hole punching; public inbound services still need a public IP, IPv6, or a relay".into(),
            ..Default::default()
        };
    }
    if results.len() >= 2 {
        return UpstreamNat {
            checked: true,
            code: "NAT4".into(),
            restricted: true,
            summary: format!(
                "Upstream symmetric NAT (NAT4, mappings changed across {} samples)",
                results.len()
            ),
            summary_en: format!(
                "Upstream symmetric NAT (NAT4, mappings changed across {} samples)",
                results.len()
            ),
            checked_at: now,
            samples: results.len(),
            servers_tried: tried,
            mapped_ip,
            mapped_port,
            same_as_wan,
            hint: "Upstream is symmetric NAT and P2P/UDP traversal is difficult; consider public IPv4, IPv6, or a VPS relay".into(),
            ..Default::default()
        };
    }
    UpstreamNat {
        checked: true,
        code: "NAT".into(),
        summary: "Upstream NAT detected (only one STUN response; cannot classify symmetric/cone)"
            .into(),
        summary_en:
            "Upstream NAT detected (only one STUN response; cannot classify symmetric/cone)".into(),
        checked_at: now,
        samples: results.len(),
        servers_tried: tried,
        mapped_ip,
        mapped_port,
        same_as_wan,
        hint: "Add more STUN servers or re-test to improve accuracy".into(),
        ..Default::default()
    }
}

pub fn detect(servers: &[String], wan_ip: &str) -> UpstreamNat {
    let sock = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => {
            return UpstreamNat {
                checked: true,
                code: "UNKNOWN".into(),
                summary: "Unable to create UDP socket; upstream NAT probe failed".into(),
                summary_en: "Unable to create UDP socket; upstream NAT probe failed".into(),
                checked_at: util::now_unix(),
                ..Default::default()
            }
        }
    };

    let (results, tried) = query_servers(&sock, servers);
    classify(&results, wan_ip, tried)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_xor_mapped() {
        let txid = [1u8; 12];
        let ip = util::parse_ipv4("203.0.113.7").unwrap() ^ MAGIC_COOKIE;
        let port: u16 = 54321 ^ 0x2112;
        let mut msg = Vec::new();
        msg.extend_from_slice(&BINDING_SUCCESS.to_be_bytes());
        msg.extend_from_slice(&12u16.to_be_bytes());
        msg.extend_from_slice(&MAGIC_BYTES);
        msg.extend_from_slice(&txid);
        msg.extend_from_slice(&ATTR_XOR_MAPPED_ADDRESS.to_be_bytes());
        msg.extend_from_slice(&8u16.to_be_bytes());
        msg.push(0);
        msg.push(1);
        msg.extend_from_slice(&port.to_be_bytes());
        msg.extend_from_slice(&ip.to_be_bytes());
        assert_eq!(
            parse_response(&msg, &txid),
            Some(("203.0.113.7".to_string(), 54321))
        );
    }

    #[test]
    fn classify_upstream_nat() {
        let pubv = classify(&[("203.0.113.7".to_string(), 54321)], "203.0.113.7", 1);
        assert_eq!(pubv.code, "PUBLIC");
        assert!(pubv.same_as_wan);

        let cone = classify(
            &[
                ("198.51.100.9".to_string(), 40000),
                ("198.51.100.9".to_string(), 40000),
                ("198.51.100.9".to_string(), 40000),
            ],
            "192.168.1.2",
            3,
        );
        assert_eq!(cone.code, "NAT1-3");
        assert_eq!(cone.samples, 3);

        let sym = classify(
            &[
                ("198.51.100.9".to_string(), 40000),
                ("198.51.100.9".to_string(), 40001),
            ],
            "192.168.1.2",
            2,
        );
        assert_eq!(sym.code, "NAT4");
        assert!(sym.restricted);

        let one = classify(&[("198.51.100.9".to_string(), 40000)], "192.168.1.2", 3);
        assert_eq!(one.code, "NAT");
        assert_eq!(one.servers_tried, 3);
    }

    #[test]
    fn parse_host_port_variants() {
        assert_eq!(
            parse_host_port("stun.example.com:3478"),
            ("stun.example.com".to_string(), 3478)
        );
        assert_eq!(
            parse_host_port("stun.example.com"),
            ("stun.example.com".to_string(), 3478)
        );
    }
}
