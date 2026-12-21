# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project overview

Asuswrt / Asuswrt-Merlin 3006 (ASUS BE-series, verified RT-BE86U) Full Cone (NAT1) plugin. It has four cooperating pieces:

- Single Rust binary `asus-fullcone-nat1` (controller, CLI, monitor daemon) for the router.
- Kernel module `xt_ASUS_FULLCONE_NAT1.ko`: IPv4 UDP Full Cone xtables target.
- Userspace iptables extension `libxt_ASUS_FULLCONE_NAT1.so` for 32-bit ARM soft-float iptables 1.4.15.
- Embedded router WebUI (`router-ui/`) and shell hooks integrated into Asuswrt JFFS scripts.

IPv4 UDP is supported by the kernel target; IPv6 is only reported/displayed and probed as upstream context. TCP port forwarding is out of scope.

## Common commands

```sh
# Rust checks (same as CI)
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked

# Run one test
cargo test --locked fake_router_apply_scope_wan_switch_and_disable
cargo test --locked config::tests

# Static aarch64 build for the router (host macOS cannot link this directly)
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# output: target/release/asus-fullcone-nat1

# Embedded admin page JavaScript syntax check (requires node)
./scripts/check-ui-js.sh

# Playwright admin page test
pip install playwright && playwright install --with-deps chromium
python3 tests/ui/test_admin_page.py

# Shellcheck (CI command)
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
```

### Kernel module and iptables extension

Both must be built in Linux arm64 (e.g. a Docker `--platform linux/arm64` container); they are not buildable on macOS directly.

```sh
# Kernel module: downloads ASUS GPL source, builds against Broadcom headers.
# Use kernel/Dockerfile.build or an arm64 image with build-base/bison/flex/bc/perl/
# openssl-dev/elfutils-dev/kmod/unzip/curl.
./scripts/build-module.sh
# outputs: dist/xt_ASUS_FULLCONE_NAT1.ko, dist/xt_ASUS_FULLCONE_NAT1.abi

# armv7 soft-float iptables extension (needs clang, ld.lld, curl, bzip2, apt-get)
./scripts/build-extension.sh
# outputs: dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh` supports overrides including `MODEL`, `KERNEL_VER`, `GPL_VERSION`, `GPL_URL`, `GPL_ZIP`, `GPL_SRC_DIR`, `ROUTER_CONFIG`, `ROUTER_VERSION_FILE`, `WORK`, `OUT`. The ASUS CDN GPL filename uses `_` in the model (`GPL_RT_BE86U_<version>.zip`), while the model name uses `-`.

`package-release.sh [outdir]` packages the Rust binary (default `target/release/asus-fullcone-nat1`), `dist/` kernel/extension artifacts, scripts, UI, kernel sources and configs; `install-router.sh <ssh-host> [dist-dir]` uploads files over the SSH channel itself (works without router `sftp-server`) and runs `install`; `install-online.sh` is the on-router one-click installer that fetches a GitHub Release archive, runs `install`, and enables the plugin.

## Architecture

- `src/main.rs` — CLI dispatch only. Commands map to `ops::*`. Hidden helper commands used by the shell UI: `status-json`, `config-value`, `ui-action`, plus daemon entries `wake`, `watchdog`, `monitor`.
- `src/ops.rs` — orchestration layer:
  - `apply_config`/`reconcile` validates topology, computes scope IPs, applies firewall rules and caches an applied signature in `/tmp/asus-fullcone-nat1/applied.sig`.
  - Config mutations use file locks (`with_config_lock`); firewall mutations use `firewall::apply` locks.
  - `run_monitor` is the daemon started by `install`/`wake`/`watchdog`; it periodically reconciles config, writes status JSON for WebUI, and rotates its log.
  - `install` copies the executable and bundled artifacts from its own directory into state dirs, installs JFFS hooks (`services-start`, `nat-start`, `firewall-start`, `service-event`), cron watchdog (`cru a asus_fullcone_nat1_watchdog`), embedded UI scripts, and spawns the monitor.
  - `UI_ASP`, `UI_WEBUI`, `UI_SERVICE` are compile-time `include_str!` values from `router-ui/`; rebuild/reinstall after editing UI files.
  - `ui_action` is the bridge from the WebUI service script to config changes and must remain compatible with `router-ui/asus-fullcone-nat1-service` (field names `asus_fullcone_nat1_*`).
  - Diagnostics (`probe`, `doctor`, `diag`) assemble status JSON and text; many status fields have English counterparts (`*_en`).
- `src/firewall.rs` — iptables/kernel interface:
  - Nat chains `ASUS_FULLCONE_NAT1_FC` (POSTROUTING) and `ASUS_FULLCONE_NAT1_PRE` (PREROUTING), target `ASUS_FULLCONE_NAT1`. Rule shape depends on scope mode (`all`/`whitelist`/`blacklist`) and always excludes the router IP; jumps are inserted first.
  - When `state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so` exists, iptables is invoked with `XTABLES_LIBDIR` pointed at that directory unless the caller already set `XTABLES_LIBDIR`.
  - Module ABI validation compares kernel release, FNV-1a of `/proc/config.gz` decompressed config, and FNV-1a of `/proc/version` against `xt_ASUS_FULLCONE_NAT1.abi`; refusal to insmod protects against incompatible Broadcom kernels. `ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1` bypasses for debugging only.
  - Conntrack cleanup prefers exact tuples from `/proc/asus_fullcone_nat1_mappings` and falls back to scanning `conntrack -L` output.
- `src/router.rs` — reads `nvram`, `ip`, `uname`, ARP and DHCP leases through executable wrappers. Detects model/firmware/architecture, active WAN interface/address, LAN bridge/subnets, extra LAN candidates, and resolves MAC/IP scope entries. Device identification drives ABI and topology checks.
- `src/config.rs` — JSON config at `state_dir()/config.json`: `enabled`, `scope { mode, devices }`, `stun_servers`, `reconcile_interval_secs` (clamped 2..3600), `menu_location` (`wan|firewall|tools|addons`), `extra_cidrs`. `sanitize()` normalizes/dedupes and drops invalid entries.
- `src/stun.rs` — minimal RFC 5389 UDP STUN probe; classifies upstream into `PUBLIC`, `NAT1-3`, `NAT`, `NAT4`, `UNKNOWN`; cache lives in runtime dir (`upstream.json`).
- `src/util.rs` — path resolution with env overrides, atomic file writes, rotating logs, PID/file locks, FNV-1a, IPv4/CIDR/MAC helpers, external command capture.
- `src/fake_tests.rs` — fake-router harness: creates temporary `nvram`, `ip`, `uname`, `iptables`, `conntrack` scripts and overrides `ASUS_FULLCONE_NAT1_*` / `FAKE_*` env vars. Tests that mutate process env must hold `util::TEST_ENV_LOCK`. New router interactions should remain injectable through these env vars/commands rather than hard-coded `/proc` paths.

### Kernel module (`kernel/xt_ASUS_FULLCONE_NAT1.c`)

Self-written minimal GPL-2.0 implementation, only for this project's needs:

- Registers `ASUS_FULLCONE_NAT1` on `NFPROTO_IPV4`, nat table, hooks `POSTROUTING` + `PREROUTING`; single range target info (`nf_nat_ipv4_multi_range_compat`).
- Outbound UDP: picks/creates mapping from internal source `(net, ifindex, local ip/port, zone)` -> external port, preserves original port if available, else allocates 1024–65535, then `nf_nat_setup_info(SRC)`; inbound UDP looks up `(net, ifindex, public port, zone)` and DNATs to the local endpoint.
- Each mapping references original conntrack tuples; a 5-second timer prunes tuples via `nf_conntrack_find_get` (with a 2-second grace period for unconfirmed conntracks), and lookup also prunes on demand. No conntrack notifier is registered.
- Proc interface `/proc/asus_fullcone_nat1_mappings`, one line per mapping tuple:
  `<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>` (the Rust parser consumes the first four columns).
- Uses standard netfilter APIs only; must be compiled against the exact ASUS/Broadcom 4.19.294 kernel sources because Broadcom changes `struct sk_buff` (`CONFIG_BCM_KF_SKB_EXT`) and `nf_nat_core.c`. Vanilla 4.19 headers compile but are not safe to deploy on the router.

### iptables extension (`kernel/libxt_ASUS_FULLCONE_NAT1.c`)

Self-written MITNC-1.0 minimal userspace target: no options, only plain `-j ASUS_FULLCONE_NAT1`, `size`/`userspacesize` = `XT_ALIGN(sizeof(struct nf_nat_ipv4_multi_range_compat))`, registers target name `ASUS_FULLCONE_NAT1`. It is compiled for `armv7a-linux-gnueabi -mfloat-abi=soft` with `-nostdinc`, no libc, and dynamically resolved `xtables_register_target`; keep its target name and size in sync with the kernel module.

### Router UI (`router-ui/`)

- `asus-fullcone-nat1-webui mount`: finds/creates `/www/user/userN.asp` + title, patches `/tmp/menuTree.js` and bind-mounts it over `/www/require/modules/menuTree.js`; `refresh` rewrites `/www/user/asus_fullcone_nat1_status.json`.
- `asus-fullcone-nat1-service`: `service-event` handler for `restart:asus_fullcone_nat1`; reads `am_settings_get asus_fullcone_nat1_*` and calls `asus-fullcone-nat1 ui-action`.
- `asus-fullcone-nat1.asp`: ASP page referencing firmware `/js/jquery.js`, `state.js`, `general.js`, etc.; has bilingual `data-en` UI and reads status JSON. Tests simulate it with a plain HTTP server and local copies of firmware JS.

## Runtime layout and conventions

- State directory default `/jffs/fullcone` (`ASUS_FULLCONE_NAT1_STATE_DIR` override): binary, `config.json`, `xt_ASUS_FULLCONE_NAT1.ko/.abi`, `xtables/` (extension + symlinks to `/usr/lib/xtables`), UI scripts, ABI marker.
- Runtime directory default `/tmp/asus-fullcone-nat1` (`ASUS_FULLCONE_NAT1_RUNTIME_DIR`): locks, `monitor.pid`, `monitor.log`, heartbeat, `applied.sig`, `last_action.json`, `actions.log`, `upstream.json`, `rule_error`.
- JFFS hooks in `/jffs/scripts/{services-start,nat-start,firewall-start,service-event}` are wrapped by `# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<`; preserve unrelated existing router script lines when editing hooks.
- Watchdog cron entry tag: `asus_fullcone_nat1_watchdog` (`cru a`/`cru d`); monitor PID detection checks `/proc/<pid>/cmdline` contains `monitor`.
- Kernel config/version snapshots live in `kernel/configs/RT-BE86U-4.19.294.{config,version}` and are used to build the ABI marker fingerprints. Firmware changes require re-capturing both and rebuilding the module.
- Licensing: userspace, UI, scripts and libxt extension are MITNC-1.0 (`LICENSE`); kernel module is GPL-2.0 (`kernel/LICENSE`). README.md is the main usage reference.
- User-facing CLI and status output is English, with matching `*_en` fields in JSON for the bilingual WebUI; keep both in sync when adding messages.
