<div align="center">

# ASUS Full Cone (NAT1) for RT-BE86U / BE-series

**Native Full Cone NAT (NAT1) support for ASUS RT-BE86U and other BE-series routers on Asuswrt / Asuswrt-Merlin 3006.**

[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/irflog/asus-fullcone-nat1?style=social)](https://github.com/irflog/asus-fullcone-nat1/stargazers)
[![Kernel module: GPL-2.0](https://img.shields.io/badge/kernel%20module-GPL--2.0-green.svg)](kernel/LICENSE)
[![Platform: ASUS BE series · aarch64](https://img.shields.io/badge/platform-ASUS%20BE%20series%20%C2%B7%20aarch64-0078D4.svg)](#supported-devices-and-requirements)
[![Language: Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](Cargo.toml)
[![GitHub](https://img.shields.io/badge/GitHub-irflog%2Fasus--fullcone--nat1-181717?logo=github)](https://github.com/irflog/asus-fullcone-nat1)

**[English](README.en.md)** | [简体中文](README.md) | [繁體中文](README.zh-TW.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

</div>

## Quick Install

Run this command on the router in a root SSH session:

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

The prebuilt release supports only **RT-BE86U on Linux 4.19.294**. Other BE models or firmware versions must build the kernel module themselves and pass the resulting package with `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz` (or `ASUS_FULLCONE_NAT1_URL`).

![Full Cone (NAT1) WebUI screenshot (Simplified Chinese)](assets/webui-cn.png)

## Table of Contents

- [Quick Install](#quick-install)
- [Overview](#overview)
- [Features](#features)
- [Supported Devices and Requirements](#supported-devices-and-requirements)
- [Architecture](#architecture)
- [Building from Source](#building-from-source)
- [Installation](#installation)
- [Usage](#usage)
- [Configuration](#configuration)
- [Firewall Rules](#firewall-rules)
- [File Layout](#file-layout)
- [How It Works](#how-it-works)
- [Limitations](#limitations)
- [Troubleshooting](#troubleshooting)
- [License](#license)

## Overview

ASUS BE-series routers (Wi-Fi 7, aarch64 / BCM4916) running Asuswrt / Asuswrt-Merlin 3006 no longer provide usable Full Cone NAT (NAT1) support. This project restores it through a self-contained kernel target (`ASUS_FULLCONE_NAT1`), a matching iptables userspace extension, a single static Rust controller/CLI/monitor binary, and an embedded router WebUI.

## Features

- Full Cone NAT (NAT1) for outbound IPv4 UDP, with enable/disable control.
- Flexible scope modes: `all`, `whitelist`, and `blacklist`.
- Devices may be specified by IPv4 address or MAC address; MAC addresses are resolved to current IPs via DHCP leases and ARP.
- Extra LAN and Guest bridge subnets can be added explicitly.
- Embedded WebUI (default location: **WAN → Full Cone (NAT1)**) with live status, rule alerts, device and module information, WAN/IPv6/upstream NAT details, rule counters, scope resolution, monitor state, action history, and configuration import/export. The UI is bilingual (Chinese/English).
- Background monitor daemon that reconciles rules after WAN switches, with a 5-minute cron watchdog, log rotation, and runtime heartbeat.
- Locked configuration mutations and serialized firewall updates.
- Conntrack cleanup when disabling or narrowing scope, using exact tuples from `/proc/asus_fullcone_nat1_mappings` and falling back to scoped UDP conntrack scanning.
- Concurrent multi-server STUN probing to classify the upstream NAT.
- Kernel module ABI verification against the running kernel release, config fingerprint, and `/proc/version` build fingerprint; mismatched modules are refused at load time.
- Complete CLI for provisioning, diagnostics, configuration, and recovery.

## Supported Devices and Requirements

| Item | Support |
|---|---|
| Router family | ASUS BE series (Wi-Fi 7, aarch64 / BCM4916); non-BE models are not supported |
| Verified model | RT-BE86U |
| Verified firmware | Asuswrt-Merlin 3006.102.9 (Linux 4.19.294, aarch64) |
| Userspace binary | Static aarch64 executable |
| iptables extension | 32-bit ARM soft-float (`libxtables.so.7` / iptables 1.4.15) |
| Kernel module | Must match the router firmware kernel. Prebuilt artifacts target only the verified firmware above. Other BE models or firmware versions require recompiling against the corresponding ASUS GPL sources and kernel config; ABI mismatches are refused at load time |

### Requirements

- Root SSH access to the router.
- JFFS custom scripts enabled (`jffs2_scripts=1` is recommended).
- The `ASUS_FULLCONE_NAT1` kernel target available, either built into the firmware or deployed as `xt_ASUS_FULLCONE_NAT1.ko` together with `libxt_ASUS_FULLCONE_NAT1.so`.
- No other Full Cone or acceleration plugin enabled at the same time.
- For building from source, see [Building from Source](#building-from-source).

## Architecture

| Component | Path | Description |
|---|---|---|
| Controller / CLI / monitor | `src/` | Single Rust binary `asus-fullcone-nat1`: orchestration (`ops.rs`), iptables and module interface (`firewall.rs`), router discovery (`router.rs`), configuration (`config.rs`), STUN probe (`stun.rs`), shared utilities (`util.rs`) |
| Kernel module | `kernel/xt_ASUS_FULLCONE_NAT1.c` | GPL-2.0 IPv4 UDP Full Cone xtables target with mapping table and proc interface |
| iptables extension | `kernel/libxt_ASUS_FULLCONE_NAT1.c` | MITNC-1.0 minimal userspace target supporting `-j ASUS_FULLCONE_NAT1` |
| Router WebUI | `router-ui/` | ASP page, mount/status script (`asus-fullcone-nat1-webui`), and service-event handler (`asus-fullcone-nat1-service`) |
| Build and deploy scripts | `scripts/` | Kernel module and extension builds, UI syntax check, release packaging, router deployment |
| Tests | `src/fake_tests.rs`, `tests/ui/` | Fake-router harness used by Rust tests; Playwright test for the admin page |

The WebUI files in `router-ui/` are embedded into the binary at compile time (`include_str!`). Rebuild and reinstall after editing them.

## Building from Source

### Prerequisites

- Rust stable toolchain with `rustfmt` and `clippy`.
- Docker for Linux arm64 builds (required for the router binary on non-Linux hosts).
- Linux arm64 environment with kernel build dependencies (see `kernel/Dockerfile.build`) for the kernel module.
- `clang`, `ld.lld`, `curl`, `bzip2`, and `apt-get`/`dpkg-deb` (or pre-extracted armel headers via `ARMEL_INCLUDE`) for the iptables extension.
- Node.js for `scripts/check-ui-js.sh`.
- Python 3 with Playwright and Chromium for the admin page test.
- `shellcheck` for script linting.

### Userspace Checks and Build

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Static aarch64 build for the router:

```sh
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# output: target/release/asus-fullcone-nat1
```

### Kernel Module and iptables Extension

Both artifacts must be built in a Linux arm64 environment (for example a Docker `--platform linux/arm64` container).

```sh
./scripts/build-module.sh
./scripts/build-extension.sh
# outputs: dist/xt_ASUS_FULLCONE_NAT1.ko
#          dist/xt_ASUS_FULLCONE_NAT1.abi
#          dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh` downloads the ASUS GPL archive, builds the module against the Broadcom-patched kernel headers, and generates the ABI marker from the snapshots in `kernel/configs/`. Supported overrides include `MODEL`, `KERNEL_VER`, `GPL_VERSION`, `GPL_URL`, `GPL_ZIP`, `GPL_SRC_DIR`, `ROUTER_CONFIG`, `ROUTER_VERSION_FILE`, `WORK`, and `OUT`. The ASUS CDN GPL filename uses `_` in the model name (`GPL_RT_BE86U_<version>.zip`), while the model name itself uses `-`.

For a different firmware build, capture the matching kernel configuration and version from the router, then rebuild:

```sh
ssh <router> 'cat /proc/config.gz' | gzip -dc > kernel/configs/<MODEL>-<KERNEL_VER>.config
ssh <router> 'cat /proc/version' > kernel/configs/<MODEL>-<KERNEL_VER>.version
MODEL=<MODEL> KERNEL_VER=<KERNEL_VER> GPL_VERSION=<GPL_VERSION> ./scripts/build-module.sh
```

The module must be compiled against the exact ASUS/Broadcom kernel sources because Broadcom modifies structures such as `struct sk_buff` (`CONFIG_BCM_KF_SKB_EXT`) and `nf_nat_core.c`. Vanilla 4.19 headers compile but are not safe to deploy on the router.

### UI Checks, Packaging, and Lint

```sh
./scripts/check-ui-js.sh
python3 tests/ui/test_admin_page.py
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
./scripts/package-release.sh [outdir]
```

`package-release.sh` packages the Rust binary (default `target/release/asus-fullcone-nat1`), `dist/` artifacts, scripts, UI, kernel sources, and configs into `<outdir>/asus-fullcone-nat1-<version>.tar.gz` with a `.sha256` checksum.

## Installation

### Automated Deployment

From a workstation with SSH access to the router:

```sh
./scripts/install-router.sh <ssh-host> [dist-dir]
# example: ./scripts/install-router.sh admin@192.168.50.1 dist
```

The script uploads the binary and any available `dist/` artifacts to `/tmp/asus-fullcone-nat1-deploy` over the SSH connection itself, then runs `install`. It does not require `sftp-server` on the router, so it works with stock Asuswrt.

### One-Click Installation

Run the following command in a root SSH session on the router:

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

The prebuilt release supports only **RT-BE86U on Linux 4.19.294**. Other BE models or firmware versions must build the kernel module themselves and pass the resulting package with `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz` (or `ASUS_FULLCONE_NAT1_URL`).

The installer downloads the latest GitHub Release archive, verifies its `.sha256` checksum when available, deploys the binary, kernel module, and iptables extension into `/jffs/fullcone`, runs `install`, and enables Full Cone NAT. Override defaults with `ASUS_FULLCONE_NAT1_REPO`, `ASUS_FULLCONE_NAT1_VERSION`, `ASUS_FULLCONE_NAT1_URL`, or `ASUS_FULLCONE_NAT1_TARBALL`.

### Manual Installation

Copy `asus-fullcone-nat1` and, when needed, `xt_ASUS_FULLCONE_NAT1.ko`, `xt_ASUS_FULLCONE_NAT1.abi`, and `libxt_ASUS_FULLCONE_NAT1.so` into the same temporary directory on the router (for example `/tmp`). `install` deploys module and extension artifacts found next to the binary.

```sh
chmod +x /tmp/asus-fullcone-nat1
/tmp/asus-fullcone-nat1 probe
/tmp/asus-fullcone-nat1 install
/tmp/asus-fullcone-nat1 enable
```

`install` requires root. It performs the following:

- Copies the executable to `/jffs/fullcone/asus-fullcone-nat1`.
- Deploys bundled module/extension artifacts into `/jffs/fullcone/`.
- Creates `/jffs/fullcone/config.json` with defaults if it does not exist.
- Installs JFFS hooks in `services-start`, `nat-start`, `firewall-start`, and `service-event`, wrapped with `# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<` markers while preserving unrelated lines.
- Installs WebUI scripts, embeds the admin page, and mounts it into the router menu.
- Registers the `asus_fullcone_nat1_watchdog` cron entry (every 5 minutes) and starts the monitor daemon.

To remove the plugin:

```sh
/jffs/fullcone/asus-fullcone-nat1 uninstall
```

## Usage

### WebUI

After installation, the admin page is available under **WAN → Full Cone (NAT1)** by default. The menu location can be changed with `menu <wan|firewall|tools|addons>`. The page displays current status, rule alerts, last action, device information, module ABI validation, WAN egress, WAN IPv6, upstream NAT, rule counters, scope resolution, and rule-monitor health. It also manages the enabled state, scope mode and devices, reconciliation interval, STUN servers, extra CIDRs, configuration import/export, rule reapplication, and action history.

### CLI

```text
asus-fullcone-nat1 <command> [arguments]
```

| Command | Description |
|---|---|
| `probe` | Run an environment check and probe the upstream NAT |
| `doctor` | Deep health check of module ABI, daemon, watchdog, network, and rules; exits non-zero on failure |
| `enable` | Enable Full Cone NAT |
| `disable` | Disable Full Cone NAT and clean up existing UDP mappings within scope |
| `status [--json]` | Show current status |
| `diagnose [--json]` | Show detailed diagnostics |
| `diag [file]` | Export a diagnostic bundle to a file, or print it to stdout |
| `reapply` | Reapply firewall rules |
| `recover` | Remove stale rules; reapply automatically when enabled |
| `stun` | Refresh upstream NAT classification |
| `scope <all\|whitelist\|blacklist> [devices...]` | Set scope mode and device list |
| `config export [file]` | Export configuration JSON |
| `config import <file>` | Import configuration JSON and apply it |
| `config reset` | Reset to defaults, disable, and clean up rules |
| `menu <wan\|firewall\|tools\|addons>` | Set the WebUI menu location |
| `wake` | Boot-time entry point: restore rules and start the monitor |
| `watchdog` | Scheduled watchdog entry point |
| `monitor` | Run the rule monitor in the foreground |
| `install` | Install to `/jffs/fullcone` and configure boot persistence |
| `uninstall` | Remove the program, rules, and boot persistence |
| `version` | Print the version |
| `help` | Print help |

CLI and status output are in English. JSON status retains matching `*_en` fields for compatibility with the bilingual WebUI.

## Configuration

Configuration is stored at `/jffs/fullcone/config.json` (mode `0600`). Example:

```json
{
  "enabled": true,
  "scope": {
    "mode": "whitelist",
    "devices": ["192.168.50.10", "aa:bb:cc:dd:ee:ff"]
  },
  "stun_servers": [
    "stun.cloudflare.com:3478",
    "stun.l.google.com:19302",
    "stun.qq.com:3478"
  ],
  "reconcile_interval_secs": 5,
  "menu_location": "wan",
  "extra_cidrs": ["192.168.2.0/24"]
}
```

| Field | Type | Default | Description |
|---|---|---|---|
| `enabled` | boolean | `false` | Whether Full Cone NAT is active |
| `scope.mode` | string | `all` | Scope mode: `all`, `whitelist`, or `blacklist` |
| `scope.devices` | string array | `[]` | Device IPv4 addresses or MAC addresses; normalized, deduplicated, and resolved via DHCP leases/ARP |
| `stun_servers` | string array | Cloudflare, Google, QQ STUN | STUN servers (`host:port`); up to 8 unique entries; falls back to defaults if empty |
| `reconcile_interval_secs` | integer | `5` | Monitor reconciliation interval; clamped to 2–3600 |
| `menu_location` | string | `wan` | WebUI menu location: `wan`, `firewall`, `tools`, or `addons` |
| `extra_cidrs` | string array | `[]` | Additional private IPv4 CIDRs (`/8`–`/32`, excluding CGNAT); up to 8 entries |

Invalid entries are dropped during sanitization. Configuration changes use file locks; firewall updates use a separate lock.

## Firewall Rules

The plugin manages two NAT chains and places their jumps first:

```sh
iptables -t nat -N ASUS_FULLCONE_NAT1_FC
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_gateway>/32 -o <wan> -j RETURN
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_cidr> -o <wan> -j ASUS_FULLCONE_NAT1
iptables -t nat -I POSTROUTING 1 -j ASUS_FULLCONE_NAT1_FC

iptables -t nat -N ASUS_FULLCONE_NAT1_PRE
iptables -t nat -A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1
iptables -t nat -I PREROUTING 1 -i <wan> -j ASUS_FULLCONE_NAT1_PRE
```

Rule shape depends on the scope mode:

| Mode | `ASUS_FULLCONE_NAT1_FC` contents |
|---|---|
| `all` | Exclude router IP, then jump to `ASUS_FULLCONE_NAT1` for every LAN CIDR |
| `whitelist` | Jump to `ASUS_FULLCONE_NAT1` for each resolved device (`/32`) only |
| `blacklist` | `RETURN` for each resolved device (`/32`), exclude router IP, then jump for every LAN CIDR |

The router IP is always excluded. When `state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so` exists, iptables is invoked with `XTABLES_LIBDIR` pointed at that directory (unless the caller already set `XTABLES_LIBDIR`), and symlinks to `/usr/lib/xtables` are created there.

## File Layout

| Path | Description |
|---|---|
| `/jffs/fullcone/asus-fullcone-nat1` | Main binary |
| `/jffs/fullcone/config.json` | Configuration |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.ko` | Kernel module |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.abi` | ABI marker |
| `/jffs/fullcone/xtables/libxt_ASUS_FULLCONE_NAT1.so` | iptables extension |
| `/jffs/fullcone/asus-fullcone-nat1.asp` | Admin page |
| `/jffs/fullcone/asus-fullcone-nat1-webui` | Page mount and status script |
| `/jffs/fullcone/asus-fullcone-nat1-service` | service-event handler |
| `/www/user/asus_fullcone_nat1_status.json` | Status JSON for the WebUI |
| `/tmp/asus-fullcone-nat1/` | Runtime state, locks, logs, PID, heartbeat, and cached probes |
| `/proc/asus_fullcone_nat1_mappings` | Kernel mapping table |

Runtime directory files include `monitor.pid`, `monitor.log`, `heartbeat`, `applied.sig`, `last_action.json`, `actions.log`, `upstream.json`, and `rule_error`.

## How It Works

### Kernel Dataplane

The kernel module registers the `ASUS_FULLCONE_NAT1` target on `NFPROTO_IPV4` in the `nat` table with `POSTROUTING` and `PREROUTING` hooks and a single-range target info (`nf_nat_ipv4_multi_range_compat`).

- **Outbound UDP:** selects or creates a mapping from the internal source `(net, ifindex, local ip/port, zone)` to an external port, preserves the original port when available, otherwise allocates from 1024–65535, then applies `nf_nat_setup_info(SRC)`.
- **Inbound UDP:** looks up `(net, ifindex, public port, zone)` and DNATs to the local endpoint.
- Each mapping references its original conntrack tuples. A 5-second timer prunes tuples via `nf_conntrack_find_get` (with a 2-second grace period for unconfirmed conntracks), and lookups also prune on demand. No conntrack notifier is registered.
- `/proc/asus_fullcone_nat1_mappings` exports one line per mapping tuple: `<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>`.

### Module ABI Verification

Before loading the module, the controller compares the running kernel release, the FNV-1a fingerprint of the decompressed `/proc/config.gz`, and the FNV-1a fingerprint of `/proc/version` against `xt_ASUS_FULLCONE_NAT1.abi`. Any mismatch causes insmod to be refused to protect against incompatible Broadcom kernels. `ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1` bypasses this check for debugging only.

### Conntrack Cleanup and STUN

On disable or scope reduction, the controller deletes affected UDP conntrack entries using exact tuples from `/proc/asus_fullcone_nat1_mappings`, falling back to scanning `conntrack -L` within scope when the proc interface is unavailable. Upstream NAT detection uses concurrent STUN probes and classifies the result as `PUBLIC`, `NAT1-3`, `NAT`, `NAT4`, or `UNKNOWN`, cached in `upstream.json`.

## Limitations

- The main LAN is always active; additional bridged LAN subnets must be added explicitly. Guest SSIDs sharing the main LAN subnet can only be controlled through IP/MAC scope.
- Dual WAN setups manage only the currently active default WAN.
- If `/proc/asus_fullcone_nat1_mappings` is unavailable, cleanup falls back to scanning UDP conntrack within scope.
- An upstream CGNAT environment cannot provide public inbound access through local Full Cone NAT.

## Troubleshooting

Start with the built-in diagnostics:

```sh
/jffs/fullcone/asus-fullcone-nat1 probe
/jffs/fullcone/asus-fullcone-nat1 doctor
/jffs/fullcone/asus-fullcone-nat1 diagnose
/jffs/fullcone/asus-fullcone-nat1 diag /tmp/nat1-diag.txt
```

The diagnostic bundle includes status, configuration, module ABI information, NAT rules, iptables targets, last action, recent action and monitor logs, and filtered `dmesg` output.

| Symptom | Resolution |
|---|---|
| Module refused to load / ABI mismatch | Capture the router's `/proc/config.gz` and `/proc/version` and rebuild against the exact GPL sources and config. Never deploy the module built for another firmware |
| `ASUS_FULLCONE_NAT1` target missing | Deploy a matching `xt_ASUS_FULLCONE_NAT1.ko` and `libxt_ASUS_FULLCONE_NAT1.so` into `/jffs/fullcone` and `/jffs/fullcone/xtables` |
| Rule alert about conflicting acceleration | Disable other Full Cone or hardware acceleration plugins before enabling this one |
| Monitor not running or watchdog cron missing | Run `asus-fullcone-nat1 watchdog` or reinstall, then inspect `/tmp/asus-fullcone-nat1/monitor.log` |
| Rules drift after WAN switch | The monitor reconciles periodically; use `reapply` to force an update or `recover` to clear stale rules |
| `scp` fails on Asuswrt | `sftp-server` may be absent; pipe files over SSH or use legacy `scp` |

## License

- Userspace program, WebUI, and scripts: MITNC-1.0 (`LICENSE`)
- `kernel/libxt_ASUS_FULLCONE_NAT1.c` (minimal iptables extension): MITNC-1.0 (`LICENSE`)
- `kernel/xt_ASUS_FULLCONE_NAT1.c` (kernel module): GPL-2.0 (`kernel/LICENSE`)

## Disclaimer

This is an independent community project and is not affiliated with or endorsed by ASUSTeK Computer Inc. ASUS, Asuswrt, and Asuswrt-Merlin are trademarks or names of their respective owners. Use at your own risk; always verify kernel module compatibility with your specific firmware before deploying.
