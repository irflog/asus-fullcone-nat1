<div align="center">

# 华硕 RT-BE86U / BE 系列 Full Cone（NAT1）插件

**为运行 Asuswrt / Asuswrt-Merlin 3006 的华硕 RT-BE86U 及 BE 系列路由器提供原生 Full Cone NAT（NAT1）支持。**

[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/irflog/asus-fullcone-nat1?style=social)](https://github.com/irflog/asus-fullcone-nat1/stargazers)
[![Kernel module: GPL-2.0](https://img.shields.io/badge/kernel%20module-GPL--2.0-green.svg)](kernel/LICENSE)
[![Platform: ASUS BE series · aarch64](https://img.shields.io/badge/platform-ASUS%20BE%20series%20%C2%B7%20aarch64-0078D4.svg)](#支持的设备与要求)
[![Language: Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](Cargo.toml)
[![GitHub](https://img.shields.io/badge/GitHub-irflog%2Fasus--fullcone--nat1-181717?logo=github)](https://github.com/irflog/asus-fullcone-nat1)

[English](README.md) | **[简体中文](README.zh-CN.md)** | [繁體中文](README.zh-TW.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

</div>

## 一键安装

在路由器 root SSH 终端中执行：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

预编译包仅支持 **RT-BE86U + Linux 4.19.294**。其他 BE 机型或固件版本需自行编译内核模块，并通过 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（或 `ASUS_FULLCONE_NAT1_URL`）指定自建包。

![Full Cone（NAT1）后台管理页面截图（简体中文）](assets/webui-cn.png)

## 目录

- [一键安装](#一键安装)
- [概述](#概述)
- [功能特性](#功能特性)
- [支持的设备与要求](#支持的设备与要求)
- [架构](#架构)
- [从源码构建](#从源码构建)
- [安装](#安装)
- [使用](#使用)
- [配置](#配置)
- [防火墙规则](#防火墙规则)
- [文件布局](#文件布局)
- [工作原理](#工作原理)
- [限制](#限制)
- [故障排查](#故障排查)
- [许可](#许可)

## 概述

华硕 BE 系列（Wi-Fi 7，aarch64 / BCM4916）路由器在 Asuswrt / Asuswrt-Merlin 3006 固件上已不再提供可用的 Full Cone NAT（NAT1）支持。本项目通过独立的内核 target（`ASUS_FULLCONE_NAT1`）、配套的 iptables 用户态扩展、单个静态 Rust 控制器/CLI/守护进程二进制以及嵌入式路由器后台管理页面，为其补齐该能力。

## 功能特性

- 出站 IPv4 UDP 的 Full Cone NAT（NAT1），支持启用与关闭。
- 灵活的生效范围模式：`all`、`whitelist`、`blacklist`。
- 设备可使用 IPv4 地址或 MAC 地址指定；MAC 地址会通过 DHCP 租约与 ARP 解析为当前 IP。
- 可显式添加额外的 LAN 与 Guest 桥接子网。
- 嵌入式 WebUI（默认位于 **WAN → Full Cone (NAT1)**）：实时状态、规则提示、设备与模块信息、WAN/IPv6/上游 NAT 信息、规则计数、范围解析、守护状态、操作历史以及配置导入导出；界面支持中英文。
- 后台规则守护进程会在 WAN 切换后重新协调规则，并配有每 5 分钟运行的 cron 看门狗、日志轮转和运行心跳。
- 配置修改使用文件锁，防火墙更新串行执行。
- 关闭或缩小范围时清理 conntrack 映射：优先使用 `/proc/asus_fullcone_nat1_mappings` 中的精确五元组，不可用时回退为按范围扫描 UDP conntrack。
- 多 STUN 服务器并发探测并分类上游 NAT 类型。
- 内核模块 ABI 校验：比对运行中的内核版本、内核配置指纹与 `/proc/version` 构建指纹，不匹配时拒绝加载。
- 完整的 CLI，覆盖部署、诊断、配置与恢复。

## 支持的设备与要求

| 项目 | 支持情况 |
|---|---|
| 路由器系列 | 华硕 BE 系列（Wi-Fi 7，aarch64 / BCM4916）；非 BE 系列不在支持范围 |
| 已验证型号 | RT-BE86U |
| 已验证固件 | Asuswrt-Merlin 3006.102.9（Linux 4.19.294，aarch64） |
| 用户态程序 | aarch64 静态二进制 |
| iptables 扩展 | 32 位 ARM soft-float（`libxtables.so.7` / iptables 1.4.15） |
| 内核模块 | 必须与路由器固件内核一致。预构建产物仅适配上述已验证固件；其它 BE 型号或固件版本需使用对应的 ASUS GPL 源码与内核配置重新编译，ABI 不匹配会在加载时被拒绝 |

### 要求

- 路由器 root SSH 权限。
- 开启 JFFS 自定义脚本（建议设置 `jffs2_scripts=1`）。
- 内核提供 `ASUS_FULLCONE_NAT1` target：可由固件内建，或同时部署 `xt_ASUS_FULLCONE_NAT1.ko` 与 `libxt_ASUS_FULLCONE_NAT1.so`。
- 不与其他 Full Cone 或加速插件同时启用。
- 从源码构建的要求见[从源码构建](#从源码构建)。

## 架构

| 组件 | 路径 | 说明 |
|---|---|---|
| 控制器 / CLI / 守护进程 | `src/` | 单个 Rust 二进制 `asus-fullcone-nat1`：流程编排（`ops.rs`）、iptables 与模块接口（`firewall.rs`）、路由器发现（`router.rs`）、配置（`config.rs`）、STUN 探测（`stun.rs`）、通用工具（`util.rs`） |
| 内核模块 | `kernel/xt_ASUS_FULLCONE_NAT1.c` | GPL-2.0 的 IPv4 UDP Full Cone xtables target，包含映射表与 proc 接口 |
| iptables 扩展 | `kernel/libxt_ASUS_FULLCONE_NAT1.c` | MITNC-1.0 许可的最小用户态 target，支持 `-j ASUS_FULLCONE_NAT1` |
| 路由器 WebUI | `router-ui/` | ASP 页面、挂载与状态脚本（`asus-fullcone-nat1-webui`）、service-event 处理脚本（`asus-fullcone-nat1-service`） |
| 构建与部署脚本 | `scripts/` | 内核模块与扩展构建、UI 语法检查、发布打包、路由器部署 |
| 测试 | `src/fake_tests.rs`、`tests/ui/` | Rust 测试使用的模拟路由器框架；后台页面 Playwright 测试 |

`router-ui/` 中的 WebUI 文件在编译时通过 `include_str!` 嵌入二进制，修改后需要重新构建并安装。

## 从源码构建

### 前置依赖

- Rust stable 工具链（含 `rustfmt` 与 `clippy`）。
- Docker，用于构建 Linux arm64 产物（在非 Linux 主机上构建路由器二进制时需要）。
- Linux arm64 构建环境及内核构建依赖（参见 `kernel/Dockerfile.build`），用于编译内核模块。
- `clang`、`ld.lld`、`curl`、`bzip2` 以及 `apt-get`/`dpkg-deb`（或通过 `ARMEL_INCLUDE` 提供预解压的 armel 头文件），用于编译 iptables 扩展。
- Node.js，用于 `scripts/check-ui-js.sh`。
- Python 3 及 Playwright、Chromium，用于后台页面测试。
- `shellcheck`，用于脚本检查。

### 用户态检查与构建

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

aarch64 静态构建（路由器使用）：

```sh
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# 输出：target/release/asus-fullcone-nat1
```

### 内核模块与 iptables 扩展

两者都必须在 Linux arm64 环境（例如 Docker `--platform linux/arm64` 容器）中构建。

```sh
./scripts/build-module.sh
./scripts/build-extension.sh
# 输出：dist/xt_ASUS_FULLCONE_NAT1.ko
#       dist/xt_ASUS_FULLCONE_NAT1.abi
#       dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh` 会下载 ASUS GPL 源码包，基于 Broadcom 修改过的内核头文件编译模块，并根据 `kernel/configs/` 中的快照生成 ABI 标记。支持覆盖的变量包括 `MODEL`、`KERNEL_VER`、`GPL_VERSION`、`GPL_URL`、`GPL_ZIP`、`GPL_SRC_DIR`、`ROUTER_CONFIG`、`ROUTER_VERSION_FILE`、`WORK`、`OUT`。ASUS CDN 上的 GPL 文件名在型号中使用 `_`（`GPL_RT_BE86U_<version>.zip`），而型号名称本身使用 `-`。

针对其它固件版本，先从路由器抓取对应的内核配置与版本信息，再重新构建：

```sh
ssh <router> 'cat /proc/config.gz' | gzip -dc > kernel/configs/<MODEL>-<KERNEL_VER>.config
ssh <router> 'cat /proc/version' > kernel/configs/<MODEL>-<KERNEL_VER>.version
MODEL=<MODEL> KERNEL_VER=<KERNEL_VER> GPL_VERSION=<GPL_VERSION> ./scripts/build-module.sh
```

内核模块必须针对对应的 ASUS/Broadcom 内核源码编译，因为 Broadcom 修改了 `struct sk_buff`（`CONFIG_BCM_KF_SKB_EXT`）以及 `nf_nat_core.c` 等结构。使用原版 4.19 头文件虽可编译，但不可安全部署到路由器上。

### UI 检查、打包与脚本检查

```sh
./scripts/check-ui-js.sh
python3 tests/ui/test_admin_page.py
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
./scripts/package-release.sh [outdir]
```

`package-release.sh` 将 Rust 二进制（默认 `target/release/asus-fullcone-nat1`）、`dist/` 产物、脚本、UI、内核源码与配置打包为 `<outdir>/asus-fullcone-nat1-<version>.tar.gz`，并生成 `.sha256` 校验文件。

## 安装

### 自动部署

在可 SSH 访问路由器的工作站上执行：

```sh
./scripts/install-router.sh <ssh-host> [dist-dir]
# 示例：./scripts/install-router.sh admin@192.168.50.1 dist
```

脚本通过 SSH 连接直接传输二进制及可用的 `dist/` 产物到路由器 `/tmp/asus-fullcone-nat1-deploy`，然后执行 `install`。无需路由器提供 `sftp-server`，原版 Asuswrt 也可直接使用。

### 一键安装

在路由器 root SSH 终端中执行：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

预编译包仅支持 **RT-BE86U + Linux 4.19.294**。其他 BE 机型或固件版本需自行编译内核模块，并通过 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（或 `ASUS_FULLCONE_NAT1_URL`）指定自建包。

脚本会从 GitHub Releases 下载最新发布包，在存在 `.sha256` 时校验完整性，将程序、内核模块与 iptables 扩展部署到 `/jffs/fullcone`，随后执行 `install` 并开启 Full Cone NAT。可通过 `ASUS_FULLCONE_NAT1_REPO`、`ASUS_FULLCONE_NAT1_VERSION`、`ASUS_FULLCONE_NAT1_URL` 或 `ASUS_FULLCONE_NAT1_TARBALL` 环境变量覆盖默认值。

### 手动安装

将 `asus-fullcone-nat1` 以及所需的 `xt_ASUS_FULLCONE_NAT1.ko`、`xt_ASUS_FULLCONE_NAT1.abi`、`libxt_ASUS_FULLCONE_NAT1.so` 复制到路由器上的同一临时目录（例如 `/tmp`）。`install` 会自动部署与二进制同目录的模块和扩展产物。

```sh
chmod +x /tmp/asus-fullcone-nat1
/tmp/asus-fullcone-nat1 probe
/tmp/asus-fullcone-nat1 install
/tmp/asus-fullcone-nat1 enable
```

`install` 需要 root 权限，会执行以下操作：

- 将程序复制到 `/jffs/fullcone/asus-fullcone-nat1`。
- 将随程序携带的模块/扩展产物部署到 `/jffs/fullcone/`。
- 若 `/jffs/fullcone/config.json` 不存在，则创建默认配置。
- 在 `services-start`、`nat-start`、`firewall-start`、`service-event` 中写入 JFFS 钩子，使用 `# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<` 标记包裹，并保留原有无关内容。
- 安装 WebUI 脚本，嵌入后台页面并挂载到路由器菜单。
- 注册 `asus_fullcone_nat1_watchdog` cron 条目（每 5 分钟运行）并启动规则守护进程。

卸载插件：

```sh
/jffs/fullcone/asus-fullcone-nat1 uninstall
```

## 使用

### WebUI

安装完成后，后台页面默认位于 **WAN → Full Cone (NAT1)**，可通过 `menu <wan|firewall|tools|addons>` 调整菜单位置。页面展示当前状态、规则提示、最近操作、设备信息、模块 ABI 校验、WAN 出口、WAN IPv6、上游 NAT、规则命中统计、范围解析与规则守护状态；同时可管理启用开关、生效范围与设备、协调间隔、STUN 服务器、额外 CIDR、配置导入导出、重新应用规则以及查看操作历史。

### CLI

```text
asus-fullcone-nat1 <命令> [参数]
```

| 命令 | 说明 |
|---|---|
| `probe` | 环境体检并探测上游 NAT |
| `doctor` | 深度体检（模块 ABI、守护进程、看门狗、网络与规则），异常时返回非零退出码 |
| `enable` | 开启 Full Cone NAT |
| `disable` | 关闭 Full Cone NAT，并清理范围内已有 UDP 映射 |
| `status [--json]` | 查看当前状态 |
| `diagnose [--json]` | 查看诊断信息 |
| `diag [文件]` | 导出诊断包到文件；未指定文件时输出到标准输出 |
| `reapply` | 重新应用防火墙规则 |
| `recover` | 清理残留规则；已启用时自动重新应用 |
| `stun` | 重新探测上游 NAT 类型 |
| `scope <all\|whitelist\|blacklist> [设备...]` | 设置生效范围与设备列表 |
| `config export [文件]` | 导出配置 JSON |
| `config import <文件>` | 导入配置 JSON 并应用 |
| `config reset` | 恢复默认配置、关闭并清理规则 |
| `menu <wan\|firewall\|tools\|addons>` | 设置 WebUI 菜单位置 |
| `wake` | 开机自启入口：恢复规则并启动守护进程 |
| `watchdog` | 定时看门狗入口 |
| `monitor` | 前台运行规则守护进程 |
| `install` | 安装到 `/jffs/fullcone` 并配置开机自启 |
| `uninstall` | 卸载程序、规则与开机自启 |
| `version` | 显示版本 |
| `help` | 显示帮助 |

CLI 与状态输出均为英文；JSON 状态仍保留对应的 `*_en` 字段以兼容双语 WebUI。

## 配置

配置文件位于 `/jffs/fullcone/config.json`（权限 `0600`）。示例：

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

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `enabled` | boolean | `false` | 是否启用 Full Cone NAT |
| `scope.mode` | string | `all` | 范围模式：`all`、`whitelist` 或 `blacklist` |
| `scope.devices` | string[] | `[]` | 设备 IPv4 或 MAC 地址；会规范化、去重，并通过 DHCP 租约/ARP 解析 |
| `stun_servers` | string[] | Cloudflare、Google、QQ STUN | STUN 服务器（`host:port`）；最多 8 个唯一条目；为空时回退默认值 |
| `reconcile_interval_secs` | integer | `5` | 守护进程协调间隔；限制在 2–3600 秒 |
| `menu_location` | string | `wan` | WebUI 菜单位置：`wan`、`firewall`、`tools` 或 `addons` |
| `extra_cidrs` | string[] | `[]` | 额外私有 IPv4 CIDR（`/8`–`/32`，不含 CGNAT 网段）；最多 8 条 |

无效条目会在规范化时被丢弃。配置修改使用文件锁，防火墙更新使用独立锁。

## 防火墙规则

插件管理两条 NAT 链，并将跳转规则插入最前面：

```sh
iptables -t nat -N ASUS_FULLCONE_NAT1_FC
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_gateway>/32 -o <wan> -j RETURN
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_cidr> -o <wan> -j ASUS_FULLCONE_NAT1
iptables -t nat -I POSTROUTING 1 -j ASUS_FULLCONE_NAT1_FC

iptables -t nat -N ASUS_FULLCONE_NAT1_PRE
iptables -t nat -A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1
iptables -t nat -I PREROUTING 1 -i <wan> -j ASUS_FULLCONE_NAT1_PRE
```

规则形态由范围模式决定：

| 模式 | `ASUS_FULLCONE_NAT1_FC` 内容 |
|---|---|
| `all` | 排除路由器 IP，然后对每个 LAN CIDR 跳转到 `ASUS_FULLCONE_NAT1` |
| `whitelist` | 仅对每个解析出的设备（`/32`）跳转到 `ASUS_FULLCONE_NAT1` |
| `blacklist` | 对每个解析出的设备（`/32`）执行 `RETURN`，排除路由器 IP，再对每个 LAN CIDR 跳转 |

路由器 IP 始终被排除。当 `state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so` 存在时，调用 iptables 会将 `XTABLES_LIBDIR` 指向该目录（除非调用方已设置 `XTABLES_LIBDIR`），并在该目录中创建指向 `/usr/lib/xtables` 的符号链接。

## 文件布局

| 路径 | 说明 |
|---|---|
| `/jffs/fullcone/asus-fullcone-nat1` | 主程序 |
| `/jffs/fullcone/config.json` | 配置文件 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.ko` | 内核模块 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.abi` | ABI 标记文件 |
| `/jffs/fullcone/xtables/libxt_ASUS_FULLCONE_NAT1.so` | iptables 扩展 |
| `/jffs/fullcone/asus-fullcone-nat1.asp` | 后台页面 |
| `/jffs/fullcone/asus-fullcone-nat1-webui` | 页面挂载与状态脚本 |
| `/jffs/fullcone/asus-fullcone-nat1-service` | service-event 处理脚本 |
| `/www/user/asus_fullcone_nat1_status.json` | WebUI 状态 JSON |
| `/tmp/asus-fullcone-nat1/` | 运行状态、锁、日志、PID、心跳与探测缓存 |
| `/proc/asus_fullcone_nat1_mappings` | 内核映射表 |

运行目录中的文件包括 `monitor.pid`、`monitor.log`、`heartbeat`、`applied.sig`、`last_action.json`、`actions.log`、`upstream.json` 与 `rule_error`。

## 工作原理

### 内核数据面

内核模块在 `NFPROTO_IPV4` 的 `nat` 表中注册 `ASUS_FULLCONE_NAT1` target，挂接 `POSTROUTING` 与 `PREROUTING` 钩子，并使用单范围 target 信息（`nf_nat_ipv4_multi_range_compat`）。

- **出站 UDP：** 根据内部源 `(net, ifindex, 本地 ip/port, zone)` 选择或创建到外部端口的映射；优先保留原端口，否则在 1024–65535 中分配，然后调用 `nf_nat_setup_info(SRC)`。
- **入站 UDP：** 查找 `(net, ifindex, 公网端口, zone)` 并 DNAT 到本地端点。
- 每个映射都会引用原始 conntrack 元组。5 秒定时器通过 `nf_conntrack_find_get` 清理元组（未确认的 conntrack 有 2 秒宽限期），查找时也会按需清理。模块不注册 conntrack notifier。
- `/proc/asus_fullcone_nat1_mappings` 每行输出一个映射元组：`<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>`。

### 模块 ABI 校验

加载模块前，控制器会将运行中的内核版本、解压后的 `/proc/config.gz` 的 FNV-1a 指纹以及 `/proc/version` 的 FNV-1a 指纹与 `xt_ASUS_FULLCONE_NAT1.abi` 对比。任何不匹配都会拒绝 insmod，以避免加载不兼容的 Broadcom 内核模块。`ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1` 仅用于调试时绕过校验。

### Conntrack 清理与 STUN

关闭功能或缩小范围时，控制器优先使用 `/proc/asus_fullcone_nat1_mappings` 中的精确元组删除受影响的 UDP conntrack 条目；proc 接口不可用时回退为在范围内扫描 `conntrack -L`。上游 NAT 探测通过并发 STUN 请求将结果分类为 `PUBLIC`、`NAT1-3`、`NAT`、`NAT4` 或 `UNKNOWN`，并缓存到 `upstream.json`。

## 限制

- 主 LAN 始终生效；其它桥接 LAN 子网需显式添加。与主 LAN 同网段的 Guest SSID 只能通过 IP/MAC 范围控制。
- 双 WAN 场景仅管理当前活动的默认 WAN。
- 若 `/proc/asus_fullcone_nat1_mappings` 不可用，清理会回退为按范围扫描 UDP conntrack。
- 上游处于 CGNAT 环境时，无法通过本机 Full Cone NAT 获得公网入站访问。

## 故障排查

首先使用内置诊断命令：

```sh
/jffs/fullcone/asus-fullcone-nat1 probe
/jffs/fullcone/asus-fullcone-nat1 doctor
/jffs/fullcone/asus-fullcone-nat1 diagnose
/jffs/fullcone/asus-fullcone-nat1 diag /tmp/nat1-diag.txt
```

诊断包包含状态、配置、模块 ABI 信息、NAT 规则、iptables target 列表、最近操作、操作与守护日志尾部以及过滤后的 `dmesg` 输出。

| 现象 | 处理方法 |
|---|---|
| 模块被拒绝加载 / ABI 不匹配 | 抓取路由器的 `/proc/config.gz` 与 `/proc/version`，使用对应的 GPL 源码与配置重新编译；切勿部署为其它固件编译的模块 |
| 缺少 `ASUS_FULLCONE_NAT1` target | 将匹配的 `xt_ASUS_FULLCONE_NAT1.ko` 与 `libxt_ASUS_FULLCONE_NAT1.so` 部署到 `/jffs/fullcone` 与 `/jffs/fullcone/xtables` |
| 规则提示与其它加速插件冲突 | 启用本项目前先停用其它 Full Cone 或硬件加速插件 |
| 守护进程未运行或看门狗 cron 缺失 | 运行 `asus-fullcone-nat1 watchdog` 或重新安装，并检查 `/tmp/asus-fullcone-nat1/monitor.log` |
| WAN 切换后规则漂移 | 守护进程会定期协调；可用 `reapply` 立即重新应用，或用 `recover` 清理残留规则 |
| Asuswrt 上 `scp` 失败 | 系统可能缺少 `sftp-server`；可通过 SSH 管道传输文件或使用旧版 `scp` |

## 许可

- 用户态程序、WebUI 与脚本：MITNC-1.0（`LICENSE`）
- `kernel/libxt_ASUS_FULLCONE_NAT1.c`（最小 iptables 扩展）：MITNC-1.0（`LICENSE`）
- `kernel/xt_ASUS_FULLCONE_NAT1.c`（内核模块）：GPL-2.0（`kernel/LICENSE`）

## 免责声明

本项目为独立社区项目，与 ASUSTeK Computer Inc. 无关联，也未获其认可。ASUS、Asuswrt 与 Asuswrt-Merlin 为其各自所有者的商标或名称。使用风险自负；部署前请务必确认内核模块与您的具体固件兼容。
