use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::util;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScopeMode {
    All,
    Whitelist,
    Blacklist,
}

impl ScopeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ScopeMode::All => "all",
            ScopeMode::Whitelist => "whitelist",
            ScopeMode::Blacklist => "blacklist",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "all" => Some(ScopeMode::All),
            "whitelist" => Some(ScopeMode::Whitelist),
            "blacklist" => Some(ScopeMode::Blacklist),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Scope {
    #[serde(default = "default_scope_mode")]
    pub mode: ScopeMode,
    #[serde(default)]
    pub devices: Vec<String>,
}

fn default_scope_mode() -> ScopeMode {
    ScopeMode::All
}

impl Default for Scope {
    fn default() -> Self {
        Scope {
            mode: ScopeMode::All,
            devices: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default = "default_stun_servers")]
    pub stun_servers: Vec<String>,
    #[serde(default = "default_reconcile_interval")]
    pub reconcile_interval_secs: u64,
    #[serde(default = "default_menu_location")]
    pub menu_location: String,
    #[serde(default)]
    pub extra_cidrs: Vec<String>,
}

fn default_stun_servers() -> Vec<String> {
    vec![
        "stun.cloudflare.com:3478".to_string(),
        "stun.l.google.com:19302".to_string(),
        "stun.qq.com:3478".to_string(),
    ]
}

fn default_reconcile_interval() -> u64 {
    5
}

fn default_menu_location() -> String {
    "wan".to_string()
}

pub const MENU_LOCATIONS: &[&str] = &["wan", "firewall", "tools", "addons"];

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: false,
            scope: Scope::default(),
            stun_servers: default_stun_servers(),
            reconcile_interval_secs: default_reconcile_interval(),
            menu_location: default_menu_location(),
            extra_cidrs: Vec::new(),
        }
    }
}

impl Config {
    pub fn load() -> Config {
        let path = util::config_path();
        Config::load_from(&path).unwrap_or_default()
    }

    pub fn load_from(path: &Path) -> Option<Config> {
        let data = fs::read(path).ok()?;
        let cfg: Config = serde_json::from_slice(&data).ok()?;
        Some(cfg.sanitize())
    }

    pub fn sanitize(mut self) -> Config {
        self.reconcile_interval_secs = self.reconcile_interval_secs.clamp(2, 3600);
        let mut stun: Vec<String> = Vec::new();
        for raw in self.stun_servers.iter() {
            let v = raw.trim().to_string();
            if v.is_empty() || v.chars().any(char::is_whitespace) {
                continue;
            }
            if !stun.contains(&v) {
                stun.push(v);
            }
            if stun.len() >= 8 {
                break;
            }
        }
        self.stun_servers = if stun.is_empty() {
            default_stun_servers()
        } else {
            stun
        };
        if !MENU_LOCATIONS.contains(&self.menu_location.as_str()) {
            self.menu_location = default_menu_location();
        }
        let mut extra: Vec<String> = Vec::new();
        for raw in self.extra_cidrs.iter() {
            let Some((net, prefix)) = util::parse_cidr(raw) else {
                continue;
            };
            if !(8..=32).contains(&prefix)
                || !util::is_private_ipv4(net)
                || util::is_cgnat_ipv4(net)
            {
                continue;
            }
            let cidr = format!("{}/{}", util::ipv4_to_string(net), prefix);
            if !extra.contains(&cidr) {
                extra.push(cidr);
            }
        }
        extra.truncate(8);
        self.extra_cidrs = extra;
        let mut devices: Vec<String> = Vec::new();
        for raw in self.scope.devices.iter() {
            let v = raw.trim().to_ascii_lowercase();
            if v.is_empty() {
                continue;
            }
            let v = if let Some(mac) = util::normalize_mac(&v) {
                mac
            } else if util::parse_ipv4(&v).is_some() {
                v
            } else {
                continue;
            };
            if !devices.contains(&v) {
                devices.push(v);
            }
        }
        self.scope.devices = devices;
        self
    }

    pub fn save(&self) -> Result<(), String> {
        let path = util::config_path();
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        util::write_atomic(path, &data, Some(0o600))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = Config::default();
        let data = serde_json::to_vec(&cfg).unwrap();
        let back: Config = serde_json::from_slice(&data).unwrap();
        assert_eq!(back.scope.mode, ScopeMode::All);
        assert!(!back.enabled);
    }

    #[test]
    fn sanitize_devices() {
        let mut cfg = Config::default();
        cfg.scope.devices = vec![
            " AA:BB:CC:DD:EE:FF ".into(),
            "aa:bb:cc:dd:ee:ff".into(),
            "".into(),
            "192.168.1.5".into(),
            "not-a-device".into(),
        ];
        cfg.menu_location = "bogus".into();
        cfg.stun_servers = vec![" stun.example.com:3478 ".into(), "".into()];
        cfg.extra_cidrs = vec![
            "192.168.2.55/24".into(),
            "192.168.2.0/24".into(),
            "100.64.1.0/24".into(),
            "1.2.3.0/24".into(),
            "bad".into(),
        ];
        let cfg = cfg.sanitize();
        assert_eq!(
            cfg.scope.devices,
            vec!["aa:bb:cc:dd:ee:ff".to_string(), "192.168.1.5".to_string()]
        );
        assert_eq!(cfg.menu_location, "wan");
        assert_eq!(cfg.stun_servers, vec!["stun.example.com:3478".to_string()]);
        assert_eq!(cfg.extra_cidrs, vec!["192.168.2.0/24".to_string()]);
    }
}
