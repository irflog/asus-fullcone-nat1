<div align="center">

# 華碩 RT-BE86U / BE 系列 Full Cone（NAT1）外掛

**為執行 Asuswrt / Asuswrt-Merlin 3006 的華碩 RT-BE86U 及 BE 系列路由器提供原生 Full Cone NAT（NAT1）支援。**

[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/irflog/asus-fullcone-nat1?style=social)](https://github.com/irflog/asus-fullcone-nat1/stargazers)
[![Kernel module: GPL-2.0](https://img.shields.io/badge/kernel%20module-GPL--2.0-green.svg)](kernel/LICENSE)
[![Platform: ASUS BE series · aarch64](https://img.shields.io/badge/platform-ASUS%20BE%20series%20%C2%B7%20aarch64-0078D4.svg)](#支援的裝置與需求)
[![Language: Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](Cargo.toml)
[![GitHub](https://img.shields.io/badge/GitHub-irflog%2Fasus--fullcone--nat1-181717?logo=github)](https://github.com/irflog/asus-fullcone-nat1)

[English](README.md) | [简体中文](README.zh-CN.md) | **[繁體中文](README.zh-TW.md)** | [日本語](README.ja.md) | [한국어](README.ko.md)

</div>

## 一鍵安裝

在路由器 root SSH 終端中執行：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

預編譯包僅支援 **RT-BE86U + Linux 4.19.294**。其他 BE 機型或韌體版本需自行編譯核心模組，並透過 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（或 `ASUS_FULLCONE_NAT1_URL`）指定自建包。

![Full Cone（NAT1）後台管理頁面截圖（繁體中文）](assets/webui-cn.png)

## 目錄

- [一鍵安裝](#一鍵安裝)
- [概述](#概述)
- [功能特性](#功能特性)
- [支援的裝置與需求](#支援的裝置與需求)
- [架構](#架構)
- [從原始碼建置](#從原始碼建置)
- [安裝](#安裝)
- [使用](#使用)
- [設定](#設定)
- [防火牆規則](#防火牆規則)
- [檔案配置](#檔案配置)
- [運作原理](#運作原理)
- [限制](#限制)
- [疑難排解](#疑難排解)
- [授權](#授權)

## 概述

華碩 BE 系列（Wi-Fi 7，aarch64 / BCM4916）路由器在 Asuswrt / Asuswrt-Merlin 3006 韌體上已不再提供可用的 Full Cone NAT（NAT1）支援。本專案透過獨立的核心 target（`ASUS_FULLCONE_NAT1`）、搭配的 iptables 使用者空間擴充、單一靜態 Rust 控制器/CLI/守護程式二進位檔，以及嵌入式路由器後台管理頁面，補齊此能力。

## 功能特性

- 針對對外 IPv4 UDP 提供 Full Cone NAT（NAT1），可啟用或停用。
- 彈性的生效範圍模式：`all`、`whitelist`、`blacklist`。
- 裝置可以 IPv4 位址或 MAC 位址指定；MAC 位址會透過 DHCP 租約與 ARP 解析為目前 IP。
- 可明確加入額外的 LAN 與 Guest 橋接子網路。
- 嵌入式 WebUI（預設位於 **WAN → Full Cone (NAT1)**）：即時狀態、規則提示、裝置與模組資訊、WAN/IPv6/上游 NAT 資訊、規則計數、範圍解析、守護狀態、操作歷史與設定匯入匯出；介面支援中英文。
- 背景規則守護程式會在 WAN 切換後重新協調規則，並具備每 5 分鐘執行的 cron 看門狗、日誌輪替與執行心跳。
- 設定變更使用檔案鎖，防火牆更新採序列化執行。
- 停用或縮小範圍時清理 conntrack 對應：優先使用 `/proc/asus_fullcone_nat1_mappings` 中的精確五元組，無法使用時退回依範圍掃描 UDP conntrack。
- 多台 STUN 伺服器並行探測並分類上游 NAT 類型。
- 核心模組 ABI 驗證：比對執行中的核心版本、核心設定指紋與 `/proc/version` 建置指紋，不符時拒絕載入。
- 完整的 CLI，涵蓋部署、診斷、設定與復原。

## 支援的裝置與需求

| 項目 | 支援情況 |
|---|---|
| 路由器系列 | 華碩 BE 系列（Wi-Fi 7，aarch64 / BCM4916）；非 BE 系列不在支援範圍 |
| 已驗證型號 | RT-BE86U |
| 已驗證韌體 | Asuswrt-Merlin 3006.102.9（Linux 4.19.294，aarch64） |
| 使用者空間程式 | aarch64 靜態二進位檔 |
| iptables 擴充 | 32 位元 ARM soft-float（`libxtables.so.7` / iptables 1.4.15） |
| 核心模組 | 必須與路由器韌體核心一致。預先建置的產物僅適用於上述已驗證韌體；其他 BE 型號或韌體版本需以對應的 ASUS GPL 原始碼與核心設定重新編譯，ABI 不符時會在載入階段被拒絕 |

### 需求

- 路由器的 root SSH 存取權限。
- 啟用 JFFS 自訂指令碼（建議設定 `jffs2_scripts=1`）。
- 核心提供 `ASUS_FULLCONE_NAT1` target：可由韌體內建，或同時部署 `xt_ASUS_FULLCONE_NAT1.ko` 與 `libxt_ASUS_FULLCONE_NAT1.so`。
- 不與其他 Full Cone 或加速外掛同時啟用。
- 從原始碼建置的需求請見[從原始碼建置](#從原始碼建置)。

## 架構

| 元件 | 路徑 | 說明 |
|---|---|---|
| 控制器 / CLI / 守護程式 | `src/` | 單一 Rust 二進位檔 `asus-fullcone-nat1`：流程協調（`ops.rs`）、iptables 與模組介面（`firewall.rs`）、路由器探索（`router.rs`）、設定（`config.rs`）、STUN 探測（`stun.rs`）、共用工具（`util.rs`） |
| 核心模組 | `kernel/xt_ASUS_FULLCONE_NAT1.c` | GPL-2.0 的 IPv4 UDP Full Cone xtables target，包含對應表與 proc 介面 |
| iptables 擴充 | `kernel/libxt_ASUS_FULLCONE_NAT1.c` | MITNC-1.0 授權的最小使用者空間 target，支援 `-j ASUS_FULLCONE_NAT1` |
| 路由器 WebUI | `router-ui/` | ASP 頁面、掛載與狀態指令碼（`asus-fullcone-nat1-webui`）、service-event 處理指令碼（`asus-fullcone-nat1-service`） |
| 建置與部署指令碼 | `scripts/` | 核心模組與擴充建置、UI 語法檢查、發佈打包、路由器部署 |
| 測試 | `src/fake_tests.rs`、`tests/ui/` | Rust 測試使用的模擬路由器框架；後台頁面 Playwright 測試 |

`router-ui/` 中的 WebUI 檔案會在編譯時透過 `include_str!` 內嵌至二進位檔，修改後需重新建置並安裝。

## 從原始碼建置

### 前置需求

- Rust stable 工具鏈（含 `rustfmt` 與 `clippy`）。
- Docker，用於建置 Linux arm64 產物（在非 Linux 主機上建置路由器二進位檔時需要）。
- Linux arm64 建置環境與核心建置相依套件（參見 `kernel/Dockerfile.build`），用於編譯核心模組。
- `clang`、`ld.lld`、`curl`、`bzip2` 以及 `apt-get`/`dpkg-deb`（或透過 `ARMEL_INCLUDE` 提供預先解壓的 armel 標頭檔），用於編譯 iptables 擴充。
- Node.js，用於 `scripts/check-ui-js.sh`。
- Python 3 與 Playwright、Chromium，用於後台頁面測試。
- `shellcheck`，用於指令碼檢查。

### 使用者空間檢查與建置

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

aarch64 靜態建置（路由器使用）：

```sh
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# 輸出：target/release/asus-fullcone-nat1
```

### 核心模組與 iptables 擴充

兩者都必須在 Linux arm64 環境（例如 Docker `--platform linux/arm64` 容器）中建置。

```sh
./scripts/build-module.sh
./scripts/build-extension.sh
# 輸出：dist/xt_ASUS_FULLCONE_NAT1.ko
#       dist/xt_ASUS_FULLCONE_NAT1.abi
#       dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh` 會下載 ASUS GPL 原始碼包，依據 Broadcom 修改過的核心標頭檔編譯模組，並根據 `kernel/configs/` 中的快照產生 ABI 標記。可覆寫的變數包括 `MODEL`、`KERNEL_VER`、`GPL_VERSION`、`GPL_URL`、`GPL_ZIP`、`GPL_SRC_DIR`、`ROUTER_CONFIG`、`ROUTER_VERSION_FILE`、`WORK`、`OUT`。ASUS CDN 上的 GPL 檔名在型號中使用 `_`（`GPL_RT_BE86U_<version>.zip`），而型號名稱本身使用 `-`。

若針對其他韌體版本，請先從路由器擷取對應的核心設定與版本資訊，再重新建置：

```sh
ssh <router> 'cat /proc/config.gz' | gzip -dc > kernel/configs/<MODEL>-<KERNEL_VER>.config
ssh <router> 'cat /proc/version' > kernel/configs/<MODEL>-<KERNEL_VER>.version
MODEL=<MODEL> KERNEL_VER=<KERNEL_VER> GPL_VERSION=<GPL_VERSION> ./scripts/build-module.sh
```

核心模組必須針對對應的 ASUS/Broadcom 核心原始碼編譯，因為 Broadcom 修改了 `struct sk_buff`（`CONFIG_BCM_KF_SKB_EXT`）以及 `nf_nat_core.c` 等結構。使用原版 4.19 標頭檔雖可編譯，但不可安全部署至路由器。

### UI 檢查、打包與指令碼檢查

```sh
./scripts/check-ui-js.sh
python3 tests/ui/test_admin_page.py
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
./scripts/package-release.sh [outdir]
```

`package-release.sh` 會將 Rust 二進位檔（預設 `target/release/asus-fullcone-nat1`）、`dist/` 產物、指令碼、UI、核心原始碼與設定打包為 `<outdir>/asus-fullcone-nat1-<version>.tar.gz`，並產生 `.sha256` 校驗檔。

## 安裝

### 自動部署

在可透過 SSH 存取路由器的工作站上執行：

```sh
./scripts/install-router.sh <ssh-host> [dist-dir]
# 範例：./scripts/install-router.sh admin@192.168.50.1 dist
```

指令碼透過 SSH 連線直接傳輸二進位檔及可用的 `dist/` 產物至路由器 `/tmp/asus-fullcone-nat1-deploy`，接著執行 `install`。不需要路由器提供 `sftp-server`，原版 Asuswrt 也可直接使用。

### 一鍵安裝

在路由器 root SSH 終端中執行：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

預編譯包僅支援 **RT-BE86U + Linux 4.19.294**。其他 BE 機型或韌體版本需自行編譯核心模組，並透過 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（或 `ASUS_FULLCONE_NAT1_URL`）指定自建包。

指令碼會從 GitHub Releases 下載最新發佈包，在提供 `.sha256` 時驗證完整性，將程式、核心模組與 iptables 擴充部署到 `/jffs/fullcone`，接著執行 `install` 並開啟 Full Cone NAT。可使用 `ASUS_FULLCONE_NAT1_REPO`、`ASUS_FULLCONE_NAT1_VERSION`、`ASUS_FULLCONE_NAT1_URL` 或 `ASUS_FULLCONE_NAT1_TARBALL` 環境變數覆寫預設值。

### 手動安裝

將 `asus-fullcone-nat1` 以及所需的 `xt_ASUS_FULLCONE_NAT1.ko`、`xt_ASUS_FULLCONE_NAT1.abi`、`libxt_ASUS_FULLCONE_NAT1.so` 複製到路由器上的同一暫存目錄（例如 `/tmp`）。`install` 會自動部署與二進位檔同目錄的模組與擴充產物。

```sh
chmod +x /tmp/asus-fullcone-nat1
/tmp/asus-fullcone-nat1 probe
/tmp/asus-fullcone-nat1 install
/tmp/asus-fullcone-nat1 enable
```

`install` 需要 root 權限，會執行下列操作：

- 將程式複製至 `/jffs/fullcone/asus-fullcone-nat1`。
- 將隨程式攜帶的模組/擴充產物部署至 `/jffs/fullcone/`。
- 若 `/jffs/fullcone/config.json` 不存在，則建立預設設定。
- 在 `services-start`、`nat-start`、`firewall-start`、`service-event` 中寫入 JFFS 鉤子，以 `# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<` 標記包覆，並保留原有無關內容。
- 安裝 WebUI 指令碼，內嵌後台頁面並掛載至路由器選單。
- 註冊 `asus_fullcone_nat1_watchdog` cron 項目（每 5 分鐘執行）並啟動規則守護程式。

移除外掛：

```sh
/jffs/fullcone/asus-fullcone-nat1 uninstall
```

## 使用

### WebUI

安裝完成後，後台頁面預設位於 **WAN → Full Cone (NAT1)**，可透過 `menu <wan|firewall|tools|addons>` 調整選單位置。頁面顯示目前狀態、規則提示、最近操作、裝置資訊、模組 ABI 驗證、WAN 出口、WAN IPv6、上游 NAT、規則命中統計、範圍解析與規則守護狀態；也可管理啟用開關、生效範圍與裝置、協調間隔、STUN 伺服器、額外 CIDR、設定匯入匯出、重新套用規則以及檢視操作歷史。

### CLI

```text
asus-fullcone-nat1 <指令> [參數]
```

| 指令 | 說明 |
|---|---|
| `probe` | 環境健檢並探測上游 NAT |
| `doctor` | 深度健檢（模組 ABI、守護程式、看門狗、網路與規則），異常時回傳非零結束碼 |
| `enable` | 啟用 Full Cone NAT |
| `disable` | 停用 Full Cone NAT，並清理範圍內既有的 UDP 對應 |
| `status [--json]` | 檢視目前狀態 |
| `diagnose [--json]` | 檢視診斷資訊 |
| `diag [檔案]` | 匯出診斷包至檔案；未指定檔案時輸出至標準輸出 |
| `reapply` | 重新套用防火牆規則 |
| `recover` | 清理殘留規則；已啟用時自動重新套用 |
| `stun` | 重新探測上游 NAT 類型 |
| `scope <all\|whitelist\|blacklist> [裝置...]` | 設定生效範圍與裝置清單 |
| `config export [檔案]` | 匯出設定 JSON |
| `config import <檔案>` | 匯入設定 JSON 並套用 |
| `config reset` | 還原預設設定、停用並清理規則 |
| `menu <wan\|firewall\|tools\|addons>` | 設定 WebUI 選單位置 |
| `wake` | 開機自啟入口：還原規則並啟動守護程式 |
| `watchdog` | 定時看門狗入口 |
| `monitor` | 前景執行規則守護程式 |
| `install` | 安裝至 `/jffs/fullcone` 並設定開機自啟 |
| `uninstall` | 移除程式、規則與開機自啟 |
| `version` | 顯示版本 |
| `help` | 顯示說明 |

CLI 與狀態輸出均為英文；JSON 狀態仍保留對應的 `*_en` 欄位以相容雙語 WebUI。

## 設定

設定檔位於 `/jffs/fullcone/config.json`（權限 `0600`）。範例：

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

| 欄位 | 類型 | 預設值 | 說明 |
|---|---|---|---|
| `enabled` | boolean | `false` | 是否啟用 Full Cone NAT |
| `scope.mode` | string | `all` | 範圍模式：`all`、`whitelist` 或 `blacklist` |
| `scope.devices` | string[] | `[]` | 裝置 IPv4 或 MAC 位址；會正規化、去重，並透過 DHCP 租約/ARP 解析 |
| `stun_servers` | string[] | Cloudflare、Google、QQ STUN | STUN 伺服器（`host:port`）；最多 8 個唯一項目；為空時退回預設值 |
| `reconcile_interval_secs` | integer | `5` | 守護程式協調間隔；限制於 2–3600 秒 |
| `menu_location` | string | `wan` | WebUI 選單位置：`wan`、`firewall`、`tools` 或 `addons` |
| `extra_cidrs` | string[] | `[]` | 額外私有 IPv4 CIDR（`/8`–`/32`，不含 CGNAT 網段）；最多 8 筆 |

無效項目會在正規化時被丟棄。設定變更使用檔案鎖，防火牆更新使用獨立鎖。

## 防火牆規則

外掛管理兩條 NAT 鏈，並將跳轉規則插入最前面：

```sh
iptables -t nat -N ASUS_FULLCONE_NAT1_FC
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_gateway>/32 -o <wan> -j RETURN
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_cidr> -o <wan> -j ASUS_FULLCONE_NAT1
iptables -t nat -I POSTROUTING 1 -j ASUS_FULLCONE_NAT1_FC

iptables -t nat -N ASUS_FULLCONE_NAT1_PRE
iptables -t nat -A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1
iptables -t nat -I PREROUTING 1 -i <wan> -j ASUS_FULLCONE_NAT1_PRE
```

規則形態由範圍模式決定：

| 模式 | `ASUS_FULLCONE_NAT1_FC` 內容 |
|---|---|
| `all` | 排除路由器 IP，接著對每個 LAN CIDR 跳轉至 `ASUS_FULLCONE_NAT1` |
| `whitelist` | 僅對每個解析出的裝置（`/32`）跳轉至 `ASUS_FULLCONE_NAT1` |
| `blacklist` | 對每個解析出的裝置（`/32`）執行 `RETURN`，排除路由器 IP，再對每個 LAN CIDR 跳轉 |

路由器 IP 一律排除。當 `state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so` 存在時，呼叫 iptables 會將 `XTABLES_LIBDIR` 指向該目錄（除非呼叫端已設定 `XTABLES_LIBDIR`），並在該目錄建立指向 `/usr/lib/xtables` 的符號連結。

## 檔案配置

| 路徑 | 說明 |
|---|---|
| `/jffs/fullcone/asus-fullcone-nat1` | 主程式 |
| `/jffs/fullcone/config.json` | 設定檔 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.ko` | 核心模組 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.abi` | ABI 標記檔 |
| `/jffs/fullcone/xtables/libxt_ASUS_FULLCONE_NAT1.so` | iptables 擴充 |
| `/jffs/fullcone/asus-fullcone-nat1.asp` | 後台頁面 |
| `/jffs/fullcone/asus-fullcone-nat1-webui` | 頁面掛載與狀態指令碼 |
| `/jffs/fullcone/asus-fullcone-nat1-service` | service-event 處理指令碼 |
| `/www/user/asus_fullcone_nat1_status.json` | WebUI 狀態 JSON |
| `/tmp/asus-fullcone-nat1/` | 執行狀態、鎖、日誌、PID、心跳與探測快取 |
| `/proc/asus_fullcone_nat1_mappings` | 核心對應表 |

執行目錄中的檔案包括 `monitor.pid`、`monitor.log`、`heartbeat`、`applied.sig`、`last_action.json`、`actions.log`、`upstream.json` 與 `rule_error`。

## 運作原理

### 核心資料平面

核心模組在 `NFPROTO_IPV4` 的 `nat` 表中註冊 `ASUS_FULLCONE_NAT1` target，掛接 `POSTROUTING` 與 `PREROUTING` 鉤子，並使用單一範圍 target 資訊（`nf_nat_ipv4_multi_range_compat`）。

- **對外 UDP：** 依據內部來源 `(net, ifindex, 本機 ip/port, zone)` 選擇或建立至外部連接埠的對應；優先保留原連接埠，否則在 1024–65535 中分配，接著呼叫 `nf_nat_setup_info(SRC)`。
- **對內 UDP：** 查詢 `(net, ifindex, 公網連接埠, zone)` 並 DNAT 至本機端點。
- 每個對應都會參照原始 conntrack 元組。5 秒計時器透過 `nf_conntrack_find_get` 清理元組（未確認的 conntrack 有 2 秒寬限期），查詢時也會視需要清理。模組不註冊 conntrack notifier。
- `/proc/asus_fullcone_nat1_mappings` 每行輸出一筆對應元組：`<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>`。

### 模組 ABI 驗證

載入模組前，控制器會將執行中的核心版本、解壓後的 `/proc/config.gz` 的 FNV-1a 指紋以及 `/proc/version` 的 FNV-1a 指紋與 `xt_ASUS_FULLCONE_NAT1.abi` 比對。任何不符都會拒絕 insmod，以避免載入不相容的 Broadcom 核心模組。`ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1` 僅供除錯時繞過驗證。

### Conntrack 清理與 STUN

停用功能或縮小範圍時，控制器優先使用 `/proc/asus_fullcone_nat1_mappings` 中的精確元組刪除受影響的 UDP conntrack 項目；proc 介面無法使用時退回在範圍內掃描 `conntrack -L`。上游 NAT 探測透過並行 STUN 請求將結果分類為 `PUBLIC`、`NAT1-3`、`NAT`、`NAT4` 或 `UNKNOWN`，並快取至 `upstream.json`。

## 限制

- 主 LAN 一律生效；其他橋接 LAN 子網路需明確加入。與主 LAN 同網段的 Guest SSID 只能透過 IP/MAC 範圍控制。
- 雙 WAN 情境僅管理目前作用中的預設 WAN。
- 若 `/proc/asus_fullcone_nat1_mappings` 無法使用，清理會退回依範圍掃描 UDP conntrack。
- 上游處於 CGNAT 環境時，無法透過本機 Full Cone NAT 取得公網入站存取。

## 疑難排解

先使用內建診斷指令：

```sh
/jffs/fullcone/asus-fullcone-nat1 probe
/jffs/fullcone/asus-fullcone-nat1 doctor
/jffs/fullcone/asus-fullcone-nat1 diagnose
/jffs/fullcone/asus-fullcone-nat1 diag /tmp/nat1-diag.txt
```

診斷包包含狀態、設定、模組 ABI 資訊、NAT 規則、iptables target 清單、最近操作、操作與守護日誌尾端以及過濾後的 `dmesg` 輸出。

| 現象 | 處理方式 |
|---|---|
| 模組被拒絕載入 / ABI 不符 | 擷取路由器的 `/proc/config.gz` 與 `/proc/version`，使用對應的 GPL 原始碼與設定重新編譯；切勿部署為其他韌體編譯的模組 |
| 缺少 `ASUS_FULLCONE_NAT1` target | 將相符的 `xt_ASUS_FULLCONE_NAT1.ko` 與 `libxt_ASUS_FULLCONE_NAT1.so` 部署至 `/jffs/fullcone` 與 `/jffs/fullcone/xtables` |
| 規則提示與其他加速外掛衝突 | 啟用本專案前先停用其他 Full Cone 或硬體加速外掛 |
| 守護程式未執行或看門狗 cron 缺失 | 執行 `asus-fullcone-nat1 watchdog` 或重新安裝，並檢查 `/tmp/asus-fullcone-nat1/monitor.log` |
| WAN 切換後規則偏移 | 守護程式會定期協調；可用 `reapply` 立即重新套用，或用 `recover` 清理殘留規則 |
| Asuswrt 上 `scp` 失敗 | 系統可能缺少 `sftp-server`；可透過 SSH 管道傳輸檔案或使用舊版 `scp` |

## 授權

- 使用者空間程式、WebUI 與指令碼：MITNC-1.0（`LICENSE`）
- `kernel/libxt_ASUS_FULLCONE_NAT1.c`（最小 iptables 擴充）：MITNC-1.0（`LICENSE`）
- `kernel/xt_ASUS_FULLCONE_NAT1.c`（核心模組）：GPL-2.0（`kernel/LICENSE`）

## 免責聲明

本專案為獨立社群專案，與 ASUSTeK Computer Inc. 無關，亦未獲其認可。ASUS、Asuswrt 與 Asuswrt-Merlin 為其各自所有者的商標或名稱。使用風險自負；部署前請務必確認核心模組與您的特定韌體相容。
