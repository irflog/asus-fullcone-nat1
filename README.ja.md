<div align="center">

# ASUS RT-BE86U / BE シリーズ向け Full Cone（NAT1）プラグイン

**Asuswrt / Asuswrt-Merlin 3006 を搭載した ASUS RT-BE86U および BE シリーズルーターにネイティブな Full Cone NAT（NAT1）サポートを提供します。**

[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/irflog/asus-fullcone-nat1?style=social)](https://github.com/irflog/asus-fullcone-nat1/stargazers)
[![Kernel module: GPL-2.0](https://img.shields.io/badge/kernel%20module-GPL--2.0-green.svg)](kernel/LICENSE)
[![Platform: ASUS BE series · aarch64](https://img.shields.io/badge/platform-ASUS%20BE%20series%20%C2%B7%20aarch64-0078D4.svg)](#対応機種と要件)
[![Language: Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](Cargo.toml)
[![GitHub](https://img.shields.io/badge/GitHub-irflog%2Fasus--fullcone--nat1-181717?logo=github)](https://github.com/irflog/asus-fullcone-nat1)

[English](README.md) | [简体中文](README.zh-CN.md) | [繁體中文](README.zh-TW.md) | **[日本語](README.ja.md)** | [한국어](README.ko.md)

</div>

## クイックインストール

ルーターの root SSH セッションで実行します：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

プリビルド版は **RT-BE86U + Linux 4.19.294** のみ対応です。他の BE シリーズやファームウェアではカーネルモジュールを自身でビルドし、`ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（または `ASUS_FULLCONE_NAT1_URL`）で指定してください。

![Full Cone（NAT1）WebUI スクリーンショット（簡体字中国語）](assets/webui-cn.png)

## 目次

- [クイックインストール](#クイックインストール)
- [概要](#概要)
- [機能](#機能)
- [対応機種と要件](#対応機種と要件)
- [アーキテクチャ](#アーキテクチャ)
- [ソースからのビルド](#ソースからのビルド)
- [インストール](#インストール)
- [使い方](#使い方)
- [設定](#設定)
- [ファイアウォールルール](#ファイアウォールルール)
- [ファイル構成](#ファイル構成)
- [仕組み](#仕組み)
- [制限事項](#制限事項)
- [トラブルシューティング](#トラブルシューティング)
- [ライセンス](#ライセンス)

## 概要

ASUS BE シリーズ（Wi-Fi 7、aarch64 / BCM4916）ルーター向けの Asuswrt / Asuswrt-Merlin 3006 では、利用可能な Full Cone NAT（NAT1）サポートが提供されなくなりました。本プロジェクトは、独立したカーネルターゲット（`ASUS_FULLCONE_NAT1`）、対応する iptables ユーザースペース拡張、単一の静的 Rust バイナリ（コントローラー／CLI／モニター）、および組み込みのルーター WebUI により、この機能を復元します。

## 機能

- 発信 IPv4 UDP に対する Full Cone NAT（NAT1）の有効化・無効化。
- 柔軟なスコープモード：`all`、`whitelist`、`blacklist`。
- デバイスは IPv4 アドレスまたは MAC アドレスで指定可能。MAC アドレスは DHCP リースと ARP から現在の IP に解決されます。
- 追加の LAN／ゲストブリッジサブネットを明示的に追加可能。
- 組み込み WebUI（既定の場所：**WAN → Full Cone (NAT1)**）：稼働状態、ルール警告、デバイス／モジュール情報、WAN／IPv6／上流 NAT 情報、ルールカウンター、スコープ解決結果、モニター状態、操作履歴、設定のインポート／エクスポートを表示。UI は中国語／英語のバイリンガル対応です。
- バックグラウンドのモニターデーモンが WAN 切替後にルールを再調整。5 分ごとの cron ウォッチドッグ、ログローテーション、稼働ハートビートを備えます。
- 設定変更はファイルロックで直列化され、ファイアウォール更新も排他制御されます。
- 無効化やスコープ縮小時に conntrack エントリをクリーンアップ。`/proc/asus_fullcone_nat1_mappings` の正確なタプルを優先し、利用できない場合はスコープ内の UDP conntrack スキャンにフォールバックします。
- 複数の STUN サーバーで並行プローブし、上流 NAT を分類します。
- カーネルモジュールの ABI 検証：稼働中のカーネルリリース、カーネル設定のフィンガープリント、`/proc/version` のビルドフィンガープリントを照合し、不一致時は読み込みを拒否します。
- デプロイ、診断、設定、復旧を網羅する CLI。

## 対応機種と要件

| 項目 | 対応状況 |
|---|---|
| ルーターシリーズ | ASUS BE シリーズ（Wi-Fi 7、aarch64 / BCM4916）。非 BE シリーズは対象外 |
| 検証済みモデル | RT-BE86U |
| 検証済みファームウェア | Asuswrt-Merlin 3006.102.9（Linux 4.19.294、aarch64） |
| ユーザースペースバイナリ | aarch64 静的バイナリ |
| iptables 拡張 | 32 ビット ARM soft-float（`libxtables.so.7` / iptables 1.4.15） |
| カーネルモジュール | ルーターのファームウェアカーネルと一致する必要があります。事前ビルド済み成果物は上記検証済みファームウェア専用です。他の BE モデルやファームウェアバージョンでは、対応する ASUS GPL ソースとカーネル設定で再ビルドが必要です。ABI が一致しない場合は読み込み時に拒否されます |

### 要件

- ルーターへの root SSH アクセス。
- JFFS カスタムスクリプトの有効化（`jffs2_scripts=1` を推奨）。
- `ASUS_FULLCONE_NAT1` カーネルターゲットの利用可能性：ファームウェアに内蔵されているか、`xt_ASUS_FULLCONE_NAT1.ko` と `libxt_ASUS_FULLCONE_NAT1.so` をデプロイして提供します。
- 他の Full Cone／高速化プラグインと同時に有効化しないこと。
- ソースからビルドする場合の要件は[ソースからのビルド](#ソースからのビルド)を参照してください。

## アーキテクチャ

| コンポーネント | パス | 説明 |
|---|---|---|
| コントローラー／CLI／モニター | `src/` | 単一の Rust バイナリ `asus-fullcone-nat1`：オーケストレーション（`ops.rs`）、iptables とモジュールインターフェース（`firewall.rs`）、ルーター検出（`router.rs`）、設定（`config.rs`）、STUN プローブ（`stun.rs`）、共通ユーティリティ（`util.rs`） |
| カーネルモジュール | `kernel/xt_ASUS_FULLCONE_NAT1.c` | GPL-2.0 の IPv4 UDP Full Cone xtables ターゲット。マッピングテーブルと proc インターフェースを含む |
| iptables 拡張 | `kernel/libxt_ASUS_FULLCONE_NAT1.c` | MITNC-1.0 ライセンスの最小ユーザースペースターゲット。`-j ASUS_FULLCONE_NAT1` をサポート |
| ルーター WebUI | `router-ui/` | ASP ページ、マウント／ステータススクリプト（`asus-fullcone-nat1-webui`）、service-event ハンドラー（`asus-fullcone-nat1-service`） |
| ビルド／デプロイスクリプト | `scripts/` | カーネルモジュールと拡張のビルド、UI 構文チェック、リリースパッケージング、ルーターへのデプロイ |
| テスト | `src/fake_tests.rs`、`tests/ui/` | Rust テスト用のフェイクルーターハーネス、管理ページの Playwright テスト |

`router-ui/` の WebUI ファイルはコンパイル時に `include_str!` でバイナリへ埋め込まれます。編集後は再ビルドと再インストールが必要です。

## ソースからのビルド

### 前提条件

- Rust stable ツールチェーン（`rustfmt` と `clippy` を含む）。
- Docker（非 Linux ホストでルーター向け Linux arm64 バイナリをビルドする場合に必要）。
- カーネルモジュール用の Linux arm64 ビルド環境とカーネルビルド依存関係（`kernel/Dockerfile.build` を参照）。
- iptables 拡張用の `clang`、`ld.lld`、`curl`、`bzip2`、および `apt-get`/`dpkg-deb`（または `ARMEL_INCLUDE` で指定した展開済み armel ヘッダー）。
- `scripts/check-ui-js.sh` 用の Node.js。
- 管理ページテスト用の Python 3、Playwright、Chromium。
- スクリプト検査用の `shellcheck`。

### ユーザースペースのチェックとビルド

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

ルーター向け aarch64 静的ビルド：

```sh
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# 出力：target/release/asus-fullcone-nat1
```

### カーネルモジュールと iptables 拡張

どちらの成果物も Linux arm64 環境（例：Docker の `--platform linux/arm64` コンテナー）でビルドする必要があります。

```sh
./scripts/build-module.sh
./scripts/build-extension.sh
# 出力：dist/xt_ASUS_FULLCONE_NAT1.ko
#       dist/xt_ASUS_FULLCONE_NAT1.abi
#       dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh` は ASUS GPL アーカイブをダウンロードし、Broadcom パッチ適用済みカーネルヘッダーに対してモジュールをビルドし、`kernel/configs/` のスナップショットから ABI マーカーを生成します。上書き可能な変数には `MODEL`、`KERNEL_VER`、`GPL_VERSION`、`GPL_URL`、`GPL_ZIP`、`GPL_SRC_DIR`、`ROUTER_CONFIG`、`ROUTER_VERSION_FILE`、`WORK`、`OUT` があります。ASUS CDN の GPL ファイル名ではモデル名に `_` が使われ（`GPL_RT_BE86U_<version>.zip`）、モデル名自体は `-` を使います。

別のファームウェア向けにビルドする場合は、ルーターから対応するカーネル設定とバージョンを取得し、再ビルドします：

```sh
ssh <router> 'cat /proc/config.gz' | gzip -dc > kernel/configs/<MODEL>-<KERNEL_VER>.config
ssh <router> 'cat /proc/version' > kernel/configs/<MODEL>-<KERNEL_VER>.version
MODEL=<MODEL> KERNEL_VER=<KERNEL_VER> GPL_VERSION=<GPL_VERSION> ./scripts/build-module.sh
```

Broadcom は `struct sk_buff`（`CONFIG_BCM_KF_SKB_EXT`）や `nf_nat_core.c` などを変更しているため、カーネルモジュールは正確な ASUS/Broadcom カーネルソースに対してビルドする必要があります。バニラの 4.19 ヘッダーでもコンパイルはできますが、ルーターへのデプロイには安全ではありません。

### UI チェック、パッケージング、スクリプト検査

```sh
./scripts/check-ui-js.sh
python3 tests/ui/test_admin_page.py
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
./scripts/package-release.sh [outdir]
```

`package-release.sh` は Rust バイナリ（既定：`target/release/asus-fullcone-nat1`）、`dist/` の成果物、スクリプト、UI、カーネルソース、設定を `<outdir>/asus-fullcone-nat1-<version>.tar.gz` にまとめ、`.sha256` チェックサムを生成します。

## インストール

### 自動デプロイ

ルーターへ SSH 接続できるワークステーションで実行します：

```sh
./scripts/install-router.sh <ssh-host> [dist-dir]
# 例：./scripts/install-router.sh admin@192.168.50.1 dist
```

スクリプトは SSH 接続自体を使ってバイナリと利用可能な `dist/` 成果物をルーターの `/tmp/asus-fullcone-nat1-deploy` にアップロードし、`install` を実行します。ルーターに `sftp-server` は不要なため、標準の Asuswrt でもそのまま利用できます。

### ワンクリックインストール

ルーターの root SSH セッションで次を実行します：

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

プリビルド版は **RT-BE86U + Linux 4.19.294** のみ対応です。他の BE シリーズやファームウェアではカーネルモジュールを自身でビルドし、`ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`（または `ASUS_FULLCONE_NAT1_URL`）で指定してください。

インストーラーは最新の GitHub Release アーカイブをダウンロードし、`.sha256` があれば検証したうえで、バイナリ、カーネルモジュール、iptables 拡張を `/jffs/fullcone` に配置し、`install` を実行して Full Cone NAT を有効化します。`ASUS_FULLCONE_NAT1_REPO`、`ASUS_FULLCONE_NAT1_VERSION`、`ASUS_FULLCONE_NAT1_URL`、`ASUS_FULLCONE_NAT1_TARBALL` で既定値を上書きできます。

### 手動インストール

`asus-fullcone-nat1` と、必要に応じて `xt_ASUS_FULLCONE_NAT1.ko`、`xt_ASUS_FULLCONE_NAT1.abi`、`libxt_ASUS_FULLCONE_NAT1.so` をルーター上の同じ一時ディレクトリ（例：`/tmp`）にコピーします。`install` はバイナリと同じディレクトリにあるモジュール／拡張成果物をデプロイします。

```sh
chmod +x /tmp/asus-fullcone-nat1
/tmp/asus-fullcone-nat1 probe
/tmp/asus-fullcone-nat1 install
/tmp/asus-fullcone-nat1 enable
```

`install` は root 権限を必要とし、以下を実行します：

- 実行ファイルを `/jffs/fullcone/asus-fullcone-nat1` にコピー。
- 同梱のモジュール／拡張成果物を `/jffs/fullcone/` にデプロイ。
- `/jffs/fullcone/config.json` が存在しない場合は既定設定を作成。
- `services-start`、`nat-start`、`firewall-start`、`service-event` に JFFS フックを書き込み。`# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<` マーカーで囲み、無関係な既存行を保持。
- WebUI スクリプトをインストールし、管理ページを埋め込んでルーターメニューにマウント。
- `asus_fullcone_nat1_watchdog` cron エントリ（5 分ごと）を登録し、モニターデーモンを起動。

アンインストール：

```sh
/jffs/fullcone/asus-fullcone-nat1 uninstall
```

## 使い方

### WebUI

インストール後、管理ページは既定で **WAN → Full Cone (NAT1)** に表示されます。メニューの場所は `menu <wan|firewall|tools|addons>` で変更できます。ページには現在の状態、ルール警告、直近の操作、デバイス情報、モジュール ABI 検証、WAN 出口、WAN IPv6、上流 NAT、ルールカウンター、スコープ解決結果、ルールモニターの状態が表示されます。また、有効／無効、スコープモードとデバイス、調整間隔、STUN サーバー、追加 CIDR、設定のインポート／エクスポート、ルールの再適用、操作履歴の確認ができます。

### CLI

```text
asus-fullcone-nat1 <コマンド> [引数]
```

| コマンド | 説明 |
|---|---|
| `probe` | 環境チェックと上流 NAT のプローブ |
| `doctor` | 詳細ヘルスチェック（モジュール ABI、デーモン、ウォッチドッグ、ネットワーク、ルール）。異常時は非ゼロで終了 |
| `enable` | Full Cone NAT を有効化 |
| `disable` | Full Cone NAT を無効化し、スコープ内の既存 UDP マッピングをクリーンアップ |
| `status [--json]` | 現在の状態を表示 |
| `diagnose [--json]` | 詳細な診断情報を表示 |
| `diag [ファイル]` | 診断バンドルをファイルへ出力。ファイル未指定時は標準出力へ出力 |
| `reapply` | ファイアウォールルールを再適用 |
| `recover` | 残存ルールを削除。有効時は自動的に再適用 |
| `stun` | 上流 NAT の分類を再取得 |
| `scope <all\|whitelist\|blacklist> [デバイス...]` | スコープモードとデバイス一覧を設定 |
| `config export [ファイル]` | 設定 JSON をエクスポート |
| `config import <ファイル>` | 設定 JSON をインポートして適用 |
| `config reset` | 既定設定に戻し、無効化してルールをクリーンアップ |
| `menu <wan\|firewall\|tools\|addons>` | WebUI のメニュー位置を設定 |
| `wake` | 起動時エントリーポイント：ルールを復元しモニターを開始 |
| `watchdog` | 定期ウォッチドッグのエントリーポイント |
| `monitor` | ルールモニターをフォアグラウンドで実行 |
| `install` | `/jffs/fullcone` へインストールし起動時自動実行を設定 |
| `uninstall` | プログラム、ルール、起動時自動実行を削除 |
| `version` | バージョンを表示 |
| `help` | ヘルプを表示 |

CLI とステータス出力は英語です。JSON ステータスにはバイリンガル WebUI との互換性のため、対応する `*_en` フィールドも保持されます。

## 設定

設定ファイルは `/jffs/fullcone/config.json`（パーミッション `0600`）に保存されます。例：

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

| フィールド | 型 | 既定値 | 説明 |
|---|---|---|---|
| `enabled` | boolean | `false` | Full Cone NAT を有効にするかどうか |
| `scope.mode` | string | `all` | スコープモード：`all`、`whitelist`、`blacklist` |
| `scope.devices` | string[] | `[]` | デバイスの IPv4 アドレスまたは MAC アドレス。正規化・重複除去され、DHCP リース／ARP で解決されます |
| `stun_servers` | string[] | Cloudflare、Google、QQ の STUN | STUN サーバー（`host:port`）。最大 8 件の一意なエントリ。空の場合は既定値にフォールバック |
| `reconcile_interval_secs` | integer | `5` | モニターの調整間隔。2〜3600 秒に制限 |
| `menu_location` | string | `wan` | WebUI のメニュー位置：`wan`、`firewall`、`tools`、`addons` |
| `extra_cidrs` | string[] | `[]` | 追加のプライベート IPv4 CIDR（`/8`〜`/32`、CGNAT を除く）。最大 8 件 |

無効なエントリは正規化時に破棄されます。設定変更はファイルロックを使用し、ファイアウォール更新は別のロックを使用します。

## ファイアウォールルール

プラグインは 2 つの NAT チェーンを管理し、ジャンプルールを先頭に挿入します：

```sh
iptables -t nat -N ASUS_FULLCONE_NAT1_FC
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_gateway>/32 -o <wan> -j RETURN
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_cidr> -o <wan> -j ASUS_FULLCONE_NAT1
iptables -t nat -I POSTROUTING 1 -j ASUS_FULLCONE_NAT1_FC

iptables -t nat -N ASUS_FULLCONE_NAT1_PRE
iptables -t nat -A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1
iptables -t nat -I PREROUTING 1 -i <wan> -j ASUS_FULLCONE_NAT1_PRE
```

ルールの構成はスコープモードによって異なります：

| モード | `ASUS_FULLCONE_NAT1_FC` の内容 |
|---|---|
| `all` | ルーター IP を除外し、各 LAN CIDR に対して `ASUS_FULLCONE_NAT1` へジャンプ |
| `whitelist` | 解決された各デバイス（`/32`）に対してのみ `ASUS_FULLCONE_NAT1` へジャンプ |
| `blacklist` | 解決された各デバイス（`/32`）に `RETURN`、ルーター IP を除外し、各 LAN CIDR へジャンプ |

ルーター IP は常に除外されます。`state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so` が存在する場合、呼び出し元が `XTABLES_LIBDIR` を設定していない限り、iptables は `XTABLES_LIBDIR` をそのディレクトリに向けて実行され、`/usr/lib/xtables` へのシンボリックリンクが作成されます。

## ファイル構成

| パス | 説明 |
|---|---|
| `/jffs/fullcone/asus-fullcone-nat1` | メインバイナリ |
| `/jffs/fullcone/config.json` | 設定ファイル |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.ko` | カーネルモジュール |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.abi` | ABI マーカー |
| `/jffs/fullcone/xtables/libxt_ASUS_FULLCONE_NAT1.so` | iptables 拡張 |
| `/jffs/fullcone/asus-fullcone-nat1.asp` | 管理ページ |
| `/jffs/fullcone/asus-fullcone-nat1-webui` | ページのマウントとステータススクリプト |
| `/jffs/fullcone/asus-fullcone-nat1-service` | service-event ハンドラー |
| `/www/user/asus_fullcone_nat1_status.json` | WebUI 用ステータス JSON |
| `/tmp/asus-fullcone-nat1/` | 実行時状態、ロック、ログ、PID、ハートビート、プローブキャッシュ |
| `/proc/asus_fullcone_nat1_mappings` | カーネルのマッピングテーブル |

実行時ディレクトリには `monitor.pid`、`monitor.log`、`heartbeat`、`applied.sig`、`last_action.json`、`actions.log`、`upstream.json`、`rule_error` が含まれます。

## 仕組み

### カーネルデータプレーン

カーネルモジュールは `NFPROTO_IPV4` の `nat` テーブルに `ASUS_FULLCONE_NAT1` ターゲットを登録し、`POSTROUTING` と `PREROUTING` フック、および単一レンジのターゲット情報（`nf_nat_ipv4_multi_range_compat`）を使用します。

- **発信 UDP：** 内部ソース `(net, ifindex, local ip/port, zone)` から外部ポートへのマッピングを選択または作成します。元のポートが利用可能なら維持し、そうでなければ 1024–65535 から割り当て、`nf_nat_setup_info(SRC)` を適用します。
- **着信 UDP：** `(net, ifindex, public port, zone)` を検索し、ローカルエンドポイントへ DNAT します。
- 各マッピングは元の conntrack タプルを参照します。5 秒タイマーが `nf_conntrack_find_get` でタプルを削除し（未確認 conntrack には 2 秒の猶予期間）、検索時にもオンデマンドで削除します。conntrack ノーティファイアは登録されません。
- `/proc/asus_fullcone_nat1_mappings` はマッピングタプルを 1 行ずつ出力します：`<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>`。

### モジュール ABI 検証

モジュールを読み込む前に、コントローラーは稼働中のカーネルリリース、展開した `/proc/config.gz` の FNV-1a フィンガープリント、`/proc/version` の FNV-1a フィンガープリントを `xt_ASUS_FULLCONE_NAT1.abi` と比較します。不一致がある場合は互換性のない Broadcom カーネルの読み込みを防ぐため insmod を拒否します。`ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1` はデバッグ専用の回避手段です。

### Conntrack クリーンアップと STUN

無効化やスコープ縮小時、コントローラーは `/proc/asus_fullcone_nat1_mappings` の正確なタプルを使って影響を受ける UDP conntrack エントリを削除し、proc インターフェースが利用できない場合はスコープ内の `conntrack -L` スキャンにフォールバックします。上流 NAT の検出は並行 STUN プローブを使用し、結果を `PUBLIC`、`NAT1-3`、`NAT`、`NAT4`、`UNKNOWN` に分類して `upstream.json` にキャッシュします。

## 制限事項

- メイン LAN は常に有効です。追加のブリッジ LAN サブネットは明示的に追加する必要があります。メイン LAN と同じサブネットのゲスト SSID は IP/MAC スコープでのみ制御できます。
- デュアル WAN 環境では、現在アクティブな既定 WAN のみを管理します。
- `/proc/asus_fullcone_nat1_mappings` が利用できない場合、クリーンアップはスコープ内の UDP conntrack スキャンにフォールバックします。
- 上流が CGNAT 環境の場合、ローカルの Full Cone NAT を通じてパブリックな着信アクセスを得ることはできません。

## トラブルシューティング

まず組み込みの診断コマンドを実行してください：

```sh
/jffs/fullcone/asus-fullcone-nat1 probe
/jffs/fullcone/asus-fullcone-nat1 doctor
/jffs/fullcone/asus-fullcone-nat1 diagnose
/jffs/fullcone/asus-fullcone-nat1 diag /tmp/nat1-diag.txt
```

診断バンドルには、ステータス、設定、モジュール ABI 情報、NAT ルール、iptables ターゲット一覧、直近の操作、操作／モニターログの末尾、フィルタリング済みの `dmesg` 出力が含まれます。

| 症状 | 対処 |
|---|---|
| モジュールの読み込みが拒否される／ABI 不一致 | ルーターの `/proc/config.gz` と `/proc/version` を取得し、対応する GPL ソースと設定で再ビルドします。別のファームウェア向けにビルドしたモジュールはデプロイしないでください |
| `ASUS_FULLCONE_NAT1` ターゲットがない | 対応する `xt_ASUS_FULLCONE_NAT1.ko` と `libxt_ASUS_FULLCONE_NAT1.so` を `/jffs/fullcone` と `/jffs/fullcone/xtables` にデプロイします |
| 他の高速化プラグインとの競合警告 | 本プラグインを有効にする前に、他の Full Cone／ハードウェア高速化プラグインを無効化します |
| モニターが動作していない／ウォッチドッグ cron がない | `asus-fullcone-nat1 watchdog` を実行するか再インストールし、`/tmp/asus-fullcone-nat1/monitor.log` を確認します |
| WAN 切替後にルールがずれる | モニターが定期的に再調整します。`reapply` で即時再適用するか、`recover` で残存ルールを削除します |
| Asuswrt で `scp` が失敗する | `sftp-server` がない可能性があります。SSH 経由のパイプ転送またはレガシー `scp` を使用してください |

## ライセンス

- ユーザースペースプログラム、WebUI、スクリプト：MITNC-1.0（`LICENSE`）
- `kernel/libxt_ASUS_FULLCONE_NAT1.c`（最小 iptables 拡張）：MITNC-1.0（`LICENSE`）
- `kernel/xt_ASUS_FULLCONE_NAT1.c`（カーネルモジュール）：GPL-2.0（`kernel/LICENSE`）

## 免責事項

本プロジェクトは独立したコミュニティプロジェクトであり、ASUSTeK Computer Inc. とは提携しておらず、承認も受けていません。ASUS、Asuswrt、Asuswrt-Merlin はそれぞれの所有者の商標または名称です。ご利用は自己責任でお願いします。デプロイ前に、カーネルモジュールがお使いのファームウェアと互換性があることを必ず確認してください。
