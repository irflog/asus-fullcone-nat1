#![cfg(test)]

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use crate::util;

const NVRAM_SCRIPT: &str = r#"#!/bin/sh
if [ "$1" = "get" ]; then
  [ -f "$FAKE_NVRAM_FILE" ] || exit 0
  awk -v k="$2" 'index($0, k "=") == 1 { print substr($0, length(k) + 2); exit }' "$FAKE_NVRAM_FILE"
fi
"#;

const IP_SCRIPT: &str = r#"#!/bin/sh
dir="$FAKE_NET_DIR"
if [ "$1" = "--version" ]; then
  echo "ip utility"
  exit 0
fi
if [ "$1" = "-4" ] && [ "$2" = "route" ]; then
  [ -f "$dir/route4" ] && cat "$dir/route4"
  exit 0
fi
fam=4
dev=""
prev=""
for a in "$@"; do
  if [ "$a" = "-6" ]; then fam=6; fi
  if [ "$prev" = "dev" ]; then dev="$a"; fi
  prev="$a"
done
file="$dir/addr$fam"
[ -f "$file" ] || exit 0
if [ -n "$dev" ]; then
  grep " $dev " "$file" || true
else
  cat "$file"
fi
"#;

const CONNTRACK_SCRIPT: &str = r#"#!/bin/sh
exit 0
"#;

const UNAME_SCRIPT: &str = r#"#!/bin/sh
case "$1" in
  -r) echo "4.19.294" ;;
  -m) echo "aarch64" ;;
  *) echo "Linux" ;;
esac
"#;

const IPTABLES_SCRIPT: &str = r#"#!/bin/sh
STATE="$FAKE_IPT_STATE"
[ -f "$STATE" ] || : > "$STATE"
if [ "$1" = "--version" ]; then
  echo "iptables v1.4.15"
  exit 0
fi
if [ "$1" = "-t" ]; then
  shift 2
fi
cmd="$1"
shift || exit 1
case "$cmd" in
  -S)
    chain="${1:-}"
    if [ -n "$chain" ]; then
      case "$chain" in
        PREROUTING|POSTROUTING) grep -E "^-A $chain " "$STATE" || true ;;
        *) grep -E "^(-N $chain$|-A $chain )" "$STATE" || true ;;
      esac
    else
      cat "$STATE"
    fi
    ;;
  -N)
    grep -qxF -- "-N $1" "$STATE" || echo "-N $1" >> "$STATE"
    ;;
  -F)
    grep -v -- "^-A $1 " "$STATE" > "$STATE.tmp" 2>/dev/null || : > "$STATE.tmp"
    mv "$STATE.tmp" "$STATE"
    ;;
  -X)
    grep -vxF -- "-N $1" "$STATE" > "$STATE.tmp" 2>/dev/null || : > "$STATE.tmp"
    mv "$STATE.tmp" "$STATE"
    ;;
  -A)
    echo "-A $*" >> "$STATE"
    ;;
  -I)
    chain="$1"
    shift 2
    rule="-A $chain $*"
    awk -v chain="$chain" -v rule="$rule" 'BEGIN{done=0} { if(!done && $1=="-A" && $2==chain){print rule; done=1} print } END{if(!done) print rule}' "$STATE" > "$STATE.tmp"
    mv "$STATE.tmp" "$STATE"
    ;;
  -D)
    chain="$1"
    shift
    line="-A $chain $*"
    grep -qxF -- "$line" "$STATE" || { echo "no such rule" >&2; exit 1; }
    grep -vxF -- "$line" "$STATE" > "$STATE.tmp"
    mv "$STATE.tmp" "$STATE"
    ;;
  -C)
    chain="$1"
    shift
    grep -qxF -- "-A $chain $*" "$STATE"
    ;;
  -L)
    chain="$1"
    echo "Chain $chain (1 references)"
    echo " pkts bytes target prot opt in out source destination"
    awk -v chain="$chain" '
      $1 == "-A" && $2 == chain {
        target = ""; src = "0.0.0.0/0"; out = "*";
        for (i = 3; i <= NF; i++) {
          if ($i == "-j") target = $(i + 1);
          if ($i == "-s") src = $(i + 1);
          if ($i == "-o") out = $(i + 1);
        }
        printf "0 0 %s all -- * %s %s 0.0.0.0/0\n", target, out, src;
      }' "$STATE"
    ;;
  *)
    echo "unsupported fake iptables command: $cmd" >&2
    exit 1
    ;;
esac
"#;

struct FakeEnv {
    root: PathBuf,
    old_env: Vec<(String, Option<std::ffi::OsString>)>,
    old_path: Option<std::ffi::OsString>,
}

impl FakeEnv {
    fn new() -> Self {
        let root = env::temp_dir().join(format!(
            "asus-fullcone-nat1-fake-{}-{}",
            std::process::id(),
            util::now_unix()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("net")).unwrap();
        fs::create_dir_all(root.join("state")).unwrap();
        fs::create_dir_all(root.join("runtime")).unwrap();
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::create_dir_all(root.join("webui")).unwrap();

        let scripts = [
            ("nvram", NVRAM_SCRIPT),
            ("ip", IP_SCRIPT),
            ("uname", UNAME_SCRIPT),
            ("iptables", IPTABLES_SCRIPT),
            ("conntrack", CONNTRACK_SCRIPT),
        ];
        for (name, body) in scripts {
            let path = root.join("bin").join(name);
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(root.join("targets"), "ASUS_FULLCONE_NAT1\n").unwrap();
        fs::write(root.join("kconfig"), "CONFIG_BCM_KF_SKB_EXT=y\n").unwrap();
        fs::write(root.join("kversion"), "Linux version 4.19.294\n").unwrap();
        fs::write(
            root.join("arp"),
            "IP address HW type Flags HW address Mask Device\n",
        )
        .unwrap();
        fs::write(root.join("leases"), "").unwrap();
        fs::write(root.join("ipt_state"), "").unwrap();
        fs::write(
            root.join("nvram"),
            "productid=RT-BE86U\nodmpid=\nmodel=RT-BE86U\nfirmver=3.0.0.6\nbuildno=102\nextendno=9\n3rd-party=merlin\njffs2_scripts=1\nlan_ifname=br0\nlan_ipaddr=192.168.50.1\nlan_netmask=255.255.255.0\nwan0_proto=pppoe\nwan0_enable=1\nwan0_pppoe_ifname=ppp0\nwan0_gw_ifname=ppp0\nwans_dualwan=wan0 none\n",
        )
        .unwrap();
        fs::write(
            root.join("net/route4"),
            "default via 100.64.0.1 dev ppp0 proto static\n",
        )
        .unwrap();
        fs::write(
            root.join("net/addr4"),
            "27: br0    inet 192.168.50.1/24 brd 192.168.50.255 scope global br0\n34: ppp0   inet 100.64.0.2/32 peer 100.64.0.1/32 scope global ppp0\n29: br1    inet 192.168.2.1/24 brd 192.168.2.255 scope global br1\n",
        )
        .unwrap();
        fs::write(root.join("net/addr6"), "").unwrap();

        let mut old_env = Vec::new();
        let old_path = env::var_os("PATH");
        let old_path_str = old_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let vars = [
            ("ASUS_FULLCONE_NAT1_STATE_DIR", root.join("state")),
            ("ASUS_FULLCONE_NAT1_RUNTIME_DIR", root.join("runtime")),
            ("ASUS_FULLCONE_NAT1_SCRIPTS_DIR", root.join("scripts")),
            ("ASUS_FULLCONE_NAT1_WEBUI_DIR", root.join("webui")),
            ("ASUS_FULLCONE_NAT1_TARGETS_FILE", root.join("targets")),
            ("ASUS_FULLCONE_NAT1_ARP_FILE", root.join("arp")),
            ("ASUS_FULLCONE_NAT1_LEASES_FILE", root.join("leases")),
            ("ASUS_FULLCONE_NAT1_KCONFIG_FILE", root.join("kconfig")),
            ("ASUS_FULLCONE_NAT1_KVERSION_FILE", root.join("kversion")),
            ("FAKE_NVRAM_FILE", root.join("nvram")),
            ("FAKE_NET_DIR", root.join("net")),
            ("FAKE_IPT_STATE", root.join("ipt_state")),
            (
                "ASUS_FULLCONE_NAT1_MAPPINGS_FILE",
                root.join("missing_mappings"),
            ),
        ];
        for (k, v) in vars {
            old_env.push((k.to_string(), env::var_os(k)));
            env::set_var(k, v);
        }
        let path = format!("{}:{}", root.join("bin").display(), old_path_str);
        env::set_var("PATH", path);
        FakeEnv {
            root,
            old_env,
            old_path,
        }
    }

    fn ipt_state(&self) -> String {
        fs::read_to_string(self.root.join("ipt_state")).unwrap_or_default()
    }
}

impl Drop for FakeEnv {
    fn drop(&mut self) {
        for (k, v) in &self.old_env {
            match v {
                Some(val) => env::set_var(k, val),
                None => env::remove_var(k),
            }
        }
        if let Some(p) = &self.old_path {
            env::set_var("PATH", p);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_contains(hay: &str, needle: &str) {
    assert!(hay.contains(needle), "missing `{needle}` in:\n{hay}");
}

fn assert_not_contains(hay: &str, needle: &str) {
    assert!(!hay.contains(needle), "unexpected `{needle}` in:\n{hay}");
}

#[test]
fn fake_router_apply_scope_wan_switch_and_disable() {
    let _guard = util::TEST_ENV_LOCK.lock().unwrap();
    let env = FakeEnv::new();

    let status = crate::ops::enable().unwrap();
    assert_eq!(status["active"], true);
    let rules = env.ipt_state();
    assert_contains(
        &rules,
        "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.1/32 -o ppp0 -j RETURN",
    );
    assert_contains(
        &rules,
        "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.0/24 -o ppp0 -j ASUS_FULLCONE_NAT1",
    );
    assert_contains(&rules, "-A POSTROUTING -j ASUS_FULLCONE_NAT1_FC");
    assert_contains(&rules, "-A PREROUTING -i ppp0 -j ASUS_FULLCONE_NAT1_PRE");

    let status = crate::ops::status_json();
    assert!(status["extra_lan_candidates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["cidr"] == "192.168.2.0/24"));

    let status = crate::ops::ui_action(
        "save",
        "1",
        "whitelist",
        "192.168.50.10,192.168.2.10",
        "10",
        "stun.example.com:3478",
        "192.168.2.0/24",
    )
    .unwrap();
    assert_eq!(status["scope"]["mode"], "whitelist");
    let rules = env.ipt_state();
    assert_contains(
        &rules,
        "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.10/32 -o ppp0 -j ASUS_FULLCONE_NAT1",
    );
    assert_contains(
        &rules,
        "-A ASUS_FULLCONE_NAT1_FC -s 192.168.2.10/32 -o ppp0 -j ASUS_FULLCONE_NAT1",
    );
    let cfg = crate::config::Config::load();
    assert_eq!(cfg.reconcile_interval_secs, 10);
    assert_eq!(cfg.extra_cidrs, vec!["192.168.2.0/24".to_string()]);
    assert_eq!(cfg.stun_servers, vec!["stun.example.com:3478".to_string()]);
    assert_eq!(status["last_action"]["pending"], false);

    fs::write(
        env.root.join("nvram"),
        "productid=RT-BE86U\nodmpid=\nmodel=RT-BE86U\nfirmver=3.0.0.6\nbuildno=102\nextendno=9\n3rd-party=merlin\njffs2_scripts=1\nlan_ifname=br0\nlan_ipaddr=192.168.50.1\nlan_netmask=255.255.255.0\nwan0_proto=dhcp\nwan0_enable=1\nwan0_gw_ifname=eth2\nwans_dualwan=wan0 none\n",
    )
    .unwrap();
    fs::write(
        env.root.join("net/route4"),
        "default via 192.168.100.1 dev eth2 proto static\n",
    )
    .unwrap();
    fs::write(
        env.root.join("net/addr4"),
        "27: br0    inet 192.168.50.1/24 brd 192.168.50.255 scope global br0\n35: eth2   inet 192.168.100.20/24 brd 192.168.100.255 scope global eth2\n",
    )
    .unwrap();
    crate::ops::reapply().unwrap();
    let rules = env.ipt_state();
    assert_contains(
        &rules,
        "-A ASUS_FULLCONE_NAT1_FC -s 192.168.50.10/32 -o eth2 -j ASUS_FULLCONE_NAT1",
    );
    assert_contains(&rules, "-A PREROUTING -i eth2 -j ASUS_FULLCONE_NAT1_PRE");
    assert_not_contains(&rules, "-i ppp0 -j ASUS_FULLCONE_NAT1_PRE");
    assert_not_contains(&rules, "-o ppp0 -j ASUS_FULLCONE_NAT1");

    let status = crate::ops::disable().unwrap();
    assert_eq!(status["enabled"], false);
    let rules = env.ipt_state();
    assert_not_contains(&rules, "ASUS_FULLCONE_NAT1_FC");
    assert_not_contains(&rules, "ASUS_FULLCONE_NAT1_PRE");
}
