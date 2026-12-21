<div align="center">

# ASUS RT-BE86U / BE 시리즈 Full Cone(NAT1) 플러그인

**Asuswrt / Asuswrt-Merlin 3006을 실행하는 ASUS RT-BE86U 및 BE 시리즈 라우터에 네이티브 Full Cone NAT(NAT1) 지원을 제공합니다.**

[![License: MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/irflog/asus-fullcone-nat1?style=social)](https://github.com/irflog/asus-fullcone-nat1/stargazers)
[![Kernel module: GPL-2.0](https://img.shields.io/badge/kernel%20module-GPL--2.0-green.svg)](kernel/LICENSE)
[![Platform: ASUS BE series · aarch64](https://img.shields.io/badge/platform-ASUS%20BE%20series%20%C2%B7%20aarch64-0078D4.svg)](#지원-기기-및-요구사항)
[![Language: Rust](https://img.shields.io/badge/Rust-stable-orange.svg)](Cargo.toml)
[![GitHub](https://img.shields.io/badge/GitHub-irflog%2Fasus--fullcone--nat1-181717?logo=github)](https://github.com/irflog/asus-fullcone-nat1)

[English](README.md) | [简体中文](README.zh-CN.md) | [繁體中文](README.zh-TW.md) | [日本語](README.ja.md) | **[한국어](README.ko.md)**

</div>

## 빠른 설치

라우터의 root SSH 세션에서 실행합니다:

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

사전 빌드된 패키지는 **RT-BE86U + Linux 4.19.294**만 지원합니다. 다른 BE 모델이나 펌웨어에서는 커널 모듈을 직접 빌드한 뒤 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`(또는 `ASUS_FULLCONE_NAT1_URL`)로 지정하세요.

![Full Cone(NAT1) WebUI 스크린샷(중국어 간체)](assets/webui-cn.png)

## 목차

- [빠른 설치](#빠른-설치)
- [개요](#개요)
- [기능](#기능)
- [지원 기기 및 요구사항](#지원-기기-및-요구사항)
- [아키텍처](#아키텍처)
- [소스에서 빌드](#소스에서-빌드)
- [설치](#설치)
- [사용법](#사용법)
- [설정](#설정)
- [방화벽 규칙](#방화벽-규칙)
- [파일 구성](#파일-구성)
- [동작 원리](#동작-원리)
- [제한 사항](#제한-사항)
- [문제 해결](#문제-해결)
- [라이선스](#라이선스)

## 개요

ASUS BE 시리즈(Wi-Fi 7, aarch64 / BCM4916) 라우터의 Asuswrt / Asuswrt-Merlin 3006 펌웨어는 더 이상 사용 가능한 Full Cone NAT(NAT1) 지원을 제공하지 않습니다. 이 프로젝트는 독립된 커널 타깃(`ASUS_FULLCONE_NAT1`), 이에 맞는 iptables 사용자 공간 확장, 단일 정적 Rust 컨트롤러/CLI/모니터 바이너리, 그리고 내장 라우터 WebUI를 통해 이 기능을 복원합니다.

## 기능

- 아웃바운드 IPv4 UDP에 대한 Full Cone NAT(NAT1) 활성화/비활성화.
- 유연한 범위 모드: `all`, `whitelist`, `blacklist`.
- 기기를 IPv4 주소 또는 MAC 주소로 지정할 수 있으며, MAC 주소는 DHCP 임대와 ARP를 통해 현재 IP로 확인됩니다.
- 추가 LAN 및 Guest 브리지 서브넷을 명시적으로 추가할 수 있습니다.
- 내장 WebUI(기본 위치: **WAN → Full Cone (NAT1)**): 실시간 상태, 규칙 경고, 기기 및 모듈 정보, WAN/IPv6/업스트림 NAT 정보, 규칙 카운터, 범위 확인 결과, 모니터 상태, 작업 기록, 설정 가져오기/내보내기. UI는 중국어/영어 이중 언어를 지원합니다.
- 백그라운드 모니터 데몬이 WAN 전환 후 규칙을 재조정하며, 5분 주기 cron 워치독, 로그 순환, 런타임 하트비트를 제공합니다.
- 설정 변경은 파일 잠금으로 직렬화되고, 방화벽 업데이트도 별도로 직렬화됩니다.
- 비활성화 또는 범위 축소 시 conntrack 항목을 정리합니다. `/proc/asus_fullcone_nat1_mappings`의 정확한 튜플을 우선 사용하고, 사용할 수 없으면 범위 내 UDP conntrack 스캔으로 폴백합니다.
- 여러 STUN 서버로 병렬 프로브하여 업스트림 NAT를 분류합니다.
- 커널 모듈 ABI 검증: 실행 중인 커널 릴리스, 커널 설정 지문, `/proc/version` 빌드 지문을 비교하며 일치하지 않으면 로드를 거부합니다.
- 배포, 진단, 설정, 복구를 위한 완전한 CLI.

## 지원 기기 및 요구사항

| 항목 | 지원 현황 |
|---|---|
| 라우터 시리즈 | ASUS BE 시리즈(Wi-Fi 7, aarch64 / BCM4916); 비 BE 시리즈는 지원 대상이 아님 |
| 검증된 모델 | RT-BE86U |
| 검증된 펌웨어 | Asuswrt-Merlin 3006.102.9(Linux 4.19.294, aarch64) |
| 사용자 공간 바이너리 | aarch64 정적 바이너리 |
| iptables 확장 | 32비트 ARM soft-float(`libxtables.so.7` / iptables 1.4.15) |
| 커널 모듈 | 라우터 펌웨어 커널과 일치해야 함. 사전 빌드된 산출물은 위 검증된 펌웨어에만 적합하며, 다른 BE 모델이나 펌웨어 버전은 해당 ASUS GPL 소스와 커널 설정으로 다시 빌드해야 함. ABI가 일치하지 않으면 로드 시 거부됨 |

### 요구사항

- 라우터에 대한 root SSH 접근.
- JFFS 사용자 정의 스크립트 활성화(`jffs2_scripts=1` 권장).
- `ASUS_FULLCONE_NAT1` 커널 타깃 사용 가능: 펌웨어에 내장되어 있거나 `xt_ASUS_FULLCONE_NAT1.ko`와 `libxt_ASUS_FULLCONE_NAT1.so`를 배포하여 제공.
- 다른 Full Cone 또는 가속 플러그인과 동시에 활성화하지 않아야 함.
- 소스에서 빌드하려면 [소스에서 빌드](#소스에서-빌드)를 참조하세요.

## 아키텍처

| 구성 요소 | 경로 | 설명 |
|---|---|---|
| 컨트롤러 / CLI / 모니터 | `src/` | 단일 Rust 바이너리 `asus-fullcone-nat1`: 오케스트레이션(`ops.rs`), iptables 및 모듈 인터페이스(`firewall.rs`), 라우터 탐지(`router.rs`), 설정(`config.rs`), STUN 프로브(`stun.rs`), 공통 유틸리티(`util.rs`) |
| 커널 모듈 | `kernel/xt_ASUS_FULLCONE_NAT1.c` | GPL-2.0 IPv4 UDP Full Cone xtables 타깃, 매핑 테이블 및 proc 인터페이스 포함 |
| iptables 확장 | `kernel/libxt_ASUS_FULLCONE_NAT1.c` | MITNC-1.0 최소 사용자 공간 타깃, `-j ASUS_FULLCONE_NAT1` 지원 |
| 라우터 WebUI | `router-ui/` | ASP 페이지, 마운트/상태 스크립트(`asus-fullcone-nat1-webui`), service-event 핸들러(`asus-fullcone-nat1-service`) |
| 빌드 및 배포 스크립트 | `scripts/` | 커널 모듈 및 확장 빌드, UI 구문 검사, 릴리스 패키징, 라우터 배포 |
| 테스트 | `src/fake_tests.rs`, `tests/ui/` | Rust 테스트용 가짜 라우터 하네스, 관리 페이지 Playwright 테스트 |

`router-ui/`의 WebUI 파일은 컴파일 시 `include_str!`로 바이너리에 포함됩니다. 수정 후에는 다시 빌드하고 설치해야 합니다.

## 소스에서 빌드

### 사전 요구사항

- `rustfmt`와 `clippy`가 포함된 Rust stable 툴체인.
- Linux arm64 빌드용 Docker(비 Linux 호스트에서 라우터용 바이너리를 빌드할 때 필요).
- 커널 모듈용 Linux arm64 빌드 환경 및 커널 빌드 의존성(`kernel/Dockerfile.build` 참조).
- iptables 확장용 `clang`, `ld.lld`, `curl`, `bzip2`, 그리고 `apt-get`/`dpkg-deb`(또는 `ARMEL_INCLUDE`로 지정한 사전 추출된 armel 헤더).
- `scripts/check-ui-js.sh`용 Node.js.
- 관리 페이지 테스트용 Python 3, Playwright, Chromium.
- 스크립트 검사용 `shellcheck`.

### 사용자 공간 검사 및 빌드

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

라우터용 aarch64 정적 빌드:

```sh
docker run --rm --platform linux/arm64 -v "$PWD:/src" -w /src rust:1-alpine \
  sh -c 'apk add --no-cache gcc musl-dev && cargo build --release --locked'
# 출력: target/release/asus-fullcone-nat1
```

### 커널 모듈 및 iptables 확장

두 산출물 모두 Linux arm64 환경(예: Docker `--platform linux/arm64` 컨테이너)에서 빌드해야 합니다.

```sh
./scripts/build-module.sh
./scripts/build-extension.sh
# 출력: dist/xt_ASUS_FULLCONE_NAT1.ko
#       dist/xt_ASUS_FULLCONE_NAT1.abi
#       dist/libxt_ASUS_FULLCONE_NAT1.so
```

`build-module.sh`는 ASUS GPL 아카이브를 다운로드하고 Broadcom 패치 커널 헤더로 모듈을 빌드한 뒤 `kernel/configs/`의 스냅샷에서 ABI 마커를 생성합니다. 재정의 가능한 변수는 `MODEL`, `KERNEL_VER`, `GPL_VERSION`, `GPL_URL`, `GPL_ZIP`, `GPL_SRC_DIR`, `ROUTER_CONFIG`, `ROUTER_VERSION_FILE`, `WORK`, `OUT`입니다. ASUS CDN의 GPL 파일명은 모델에 `_`를 사용(`GPL_RT_BE86U_<version>.zip`)하고, 모델 이름 자체는 `-`를 사용합니다.

다른 펌웨어용으로 빌드하려면 라우터에서 해당 커널 설정과 버전 정보를 캡처한 다음 다시 빌드하세요:

```sh
ssh <router> 'cat /proc/config.gz' | gzip -dc > kernel/configs/<MODEL>-<KERNEL_VER>.config
ssh <router> 'cat /proc/version' > kernel/configs/<MODEL>-<KERNEL_VER>.version
MODEL=<MODEL> KERNEL_VER=<KERNEL_VER> GPL_VERSION=<GPL_VERSION> ./scripts/build-module.sh
```

Broadcom이 `struct sk_buff`(`CONFIG_BCM_KF_SKB_EXT`)와 `nf_nat_core.c` 등을 수정했으므로 커널 모듈은 정확한 ASUS/Broadcom 커널 소스로 빌드해야 합니다. 바닐라 4.19 헤더로도 컴파일은 되지만 라우터에 배포하기에는 안전하지 않습니다.

### UI 검사, 패키징, 스크립트 검사

```sh
./scripts/check-ui-js.sh
python3 tests/ui/test_admin_page.py
shellcheck -S warning router-ui/asus-fullcone-nat1-webui router-ui/asus-fullcone-nat1-service \
  scripts/build-module.sh scripts/build-extension.sh scripts/install-router.sh \
  scripts/check-ui-js.sh scripts/package-release.sh scripts/install-online.sh
./scripts/package-release.sh [outdir]
```

`package-release.sh`는 Rust 바이너리(기본값: `target/release/asus-fullcone-nat1`), `dist/` 산출물, 스크립트, UI, 커널 소스, 설정을 `<outdir>/asus-fullcone-nat1-<version>.tar.gz`로 패키징하고 `.sha256` 체크섬을 생성합니다.

## 설치

### 자동 배포

라우터에 SSH로 접속할 수 있는 워크스테이션에서 실행합니다:

```sh
./scripts/install-router.sh <ssh-host> [dist-dir]
# 예: ./scripts/install-router.sh admin@192.168.50.1 dist
```

이 스크립트는 SSH 연결 자체를 통해 바이너리와 사용 가능한 `dist/` 산출물을 라우터의 `/tmp/asus-fullcone-nat1-deploy`에 업로드한 다음 `install`을 실행합니다. 라우터에 `sftp-server`가 필요 없으므로 기본 Asuswrt에서도 그대로 사용할 수 있습니다.

### 원클릭 설치

라우터의 root SSH 세션에서 다음을 실행합니다:

```sh
curl -fsSL https://raw.githubusercontent.com/irflog/asus-fullcone-nat1/main/scripts/install-online.sh | sh
```

사전 빌드된 패키지는 **RT-BE86U + Linux 4.19.294**만 지원합니다. 다른 BE 모델이나 펌웨어에서는 커널 모듈을 직접 빌드한 뒤 `ASUS_FULLCONE_NAT1_TARBALL=/path/to/asus-fullcone-nat1-<version>.tar.gz`(또는 `ASUS_FULLCONE_NAT1_URL`)로 지정하세요.

설치 스크립트는 최신 GitHub Release 압축 파일을 다운로드하고, `.sha256`이 있으면 무결성을 검증한 뒤 바이너리, 커널 모듈, iptables 확장을 `/jffs/fullcone`에 배포하고 `install`을 실행한 다음 Full Cone NAT를 활성화합니다. `ASUS_FULLCONE_NAT1_REPO`, `ASUS_FULLCONE_NAT1_VERSION`, `ASUS_FULLCONE_NAT1_URL`, `ASUS_FULLCONE_NAT1_TARBALL` 환경 변수로 기본값을 덮어쓸 수 있습니다.

### 수동 설치

`asus-fullcone-nat1`과 필요한 경우 `xt_ASUS_FULLCONE_NAT1.ko`, `xt_ASUS_FULLCONE_NAT1.abi`, `libxt_ASUS_FULLCONE_NAT1.so`를 라우터의 같은 임시 디렉터리(예: `/tmp`)에 복사합니다. `install`은 바이너리와 같은 디렉터리에 있는 모듈/확장 산출물을 배포합니다.

```sh
chmod +x /tmp/asus-fullcone-nat1
/tmp/asus-fullcone-nat1 probe
/tmp/asus-fullcone-nat1 install
/tmp/asus-fullcone-nat1 enable
```

`install`은 root 권한이 필요하며 다음을 수행합니다:

- 실행 파일을 `/jffs/fullcone/asus-fullcone-nat1`로 복사.
- 함께 제공된 모듈/확장 산출물을 `/jffs/fullcone/`에 배포.
- `/jffs/fullcone/config.json`이 없으면 기본 설정 생성.
- `services-start`, `nat-start`, `firewall-start`, `service-event`에 JFFS 훅을 작성하며, `# >>> asus-fullcone-nat1 >>>` / `# <<< asus-fullcone-nat1 <<<` 마커로 감싸고 관련 없는 기존 줄은 보존.
- WebUI 스크립트를 설치하고 관리 페이지를 내장해 라우터 메뉴에 마운트.
- `asus_fullcone_nat1_watchdog` cron 항목(5분마다) 등록 및 모니터 데몬 시작.

제거:

```sh
/jffs/fullcone/asus-fullcone-nat1 uninstall
```

## 사용법

### WebUI

설치 후 관리 페이지는 기본적으로 **WAN → Full Cone (NAT1)**에 표시됩니다. 메뉴 위치는 `menu <wan|firewall|tools|addons>`로 변경할 수 있습니다. 페이지에는 현재 상태, 규칙 경고, 최근 작업, 기기 정보, 모듈 ABI 검증, WAN 출구, WAN IPv6, 업스트림 NAT, 규칙 카운터, 범위 확인 결과, 규칙 모니터 상태가 표시됩니다. 또한 활성화 여부, 범위 모드와 기기, 조정 간격, STUN 서버, 추가 CIDR, 설정 가져오기/내보내기, 규칙 재적용, 작업 기록 확인을 관리할 수 있습니다.

### CLI

```text
asus-fullcone-nat1 <명령> [인수]
```

| 명령 | 설명 |
|---|---|
| `probe` | 환경 점검 및 업스트림 NAT 프로브 |
| `doctor` | 심층 상태 점검(모듈 ABI, 데몬, 워치독, 네트워크, 규칙), 이상 시 0이 아닌 종료 코드 반환 |
| `enable` | Full Cone NAT 활성화 |
| `disable` | Full Cone NAT 비활성화 및 범위 내 기존 UDP 매핑 정리 |
| `status [--json]` | 현재 상태 표시 |
| `diagnose [--json]` | 상세 진단 정보 표시 |
| `diag [파일]` | 진단 번들을 파일로 내보내기. 파일을 지정하지 않으면 표준 출력으로 출력 |
| `reapply` | 방화벽 규칙 재적용 |
| `recover` | 잔여 규칙 정리. 활성화 상태이면 자동으로 재적용 |
| `stun` | 업스트림 NAT 분류 다시 조회 |
| `scope <all\|whitelist\|blacklist> [기기...]` | 범위 모드와 기기 목록 설정 |
| `config export [파일]` | 설정 JSON 내보내기 |
| `config import <파일>` | 설정 JSON 가져오기 및 적용 |
| `config reset` | 기본 설정으로 초기화하고 비활성화 및 규칙 정리 |
| `menu <wan\|firewall\|tools\|addons>` | WebUI 메뉴 위치 설정 |
| `wake` | 부팅 시 진입점: 규칙 복원 및 모니터 시작 |
| `watchdog` | 주기적 워치독 진입점 |
| `monitor` | 규칙 모니터를 포그라운드에서 실행 |
| `install` | `/jffs/fullcone`에 설치하고 부팅 시 자동 실행 구성 |
| `uninstall` | 프로그램, 규칙, 부팅 시 자동 실행 제거 |
| `version` | 버전 표시 |
| `help` | 도움말 표시 |

CLI 및 상태 출력은 영어입니다. JSON 상태에는 이중 언어 WebUI와의 호환성을 위해 대응하는 `*_en` 필드도 유지됩니다.

## 설정

설정 파일은 `/jffs/fullcone/config.json`(권한 `0600`)에 저장됩니다. 예:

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

| 필드 | 유형 | 기본값 | 설명 |
|---|---|---|---|
| `enabled` | boolean | `false` | Full Cone NAT 활성화 여부 |
| `scope.mode` | string | `all` | 범위 모드: `all`, `whitelist`, `blacklist` |
| `scope.devices` | string[] | `[]` | 기기 IPv4 또는 MAC 주소. 정규화 및 중복 제거 후 DHCP 임대/ARP로 확인 |
| `stun_servers` | string[] | Cloudflare, Google, QQ STUN | STUN 서버(`host:port`). 최대 8개의 고유 항목. 비어 있으면 기본값으로 폴백 |
| `reconcile_interval_secs` | integer | `5` | 모니터 조정 간격. 2–3600초로 제한 |
| `menu_location` | string | `wan` | WebUI 메뉴 위치: `wan`, `firewall`, `tools`, `addons` |
| `extra_cidrs` | string[] | `[]` | 추가 사설 IPv4 CIDR(`/8`–`/32`, CGNAT 제외). 최대 8개 항목 |

잘못된 항목은 정규화 과정에서 삭제됩니다. 설정 변경은 파일 잠금을 사용하고, 방화벽 업데이트는 별도 잠금을 사용합니다.

## 방화벽 규칙

플러그인은 두 개의 NAT 체인을 관리하며 점프 규칙을 맨 앞에 삽입합니다:

```sh
iptables -t nat -N ASUS_FULLCONE_NAT1_FC
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_gateway>/32 -o <wan> -j RETURN
iptables -t nat -A ASUS_FULLCONE_NAT1_FC -s <lan_cidr> -o <wan> -j ASUS_FULLCONE_NAT1
iptables -t nat -I POSTROUTING 1 -j ASUS_FULLCONE_NAT1_FC

iptables -t nat -N ASUS_FULLCONE_NAT1_PRE
iptables -t nat -A ASUS_FULLCONE_NAT1_PRE -j ASUS_FULLCONE_NAT1
iptables -t nat -I PREROUTING 1 -i <wan> -j ASUS_FULLCONE_NAT1_PRE
```

규칙 형태는 범위 모드에 따라 달라집니다:

| 모드 | `ASUS_FULLCONE_NAT1_FC` 내용 |
|---|---|
| `all` | 라우터 IP 제외 후 모든 LAN CIDR에 대해 `ASUS_FULLCONE_NAT1`로 점프 |
| `whitelist` | 확인된 각 기기(`/32`)에 대해서만 `ASUS_FULLCONE_NAT1`로 점프 |
| `blacklist` | 확인된 각 기기(`/32`)에 `RETURN`, 라우터 IP 제외 후 모든 LAN CIDR로 점프 |

라우터 IP는 항상 제외됩니다. `state_dir()/xtables/libxt_ASUS_FULLCONE_NAT1.so`가 존재하면 호출자가 `XTABLES_LIBDIR`를 이미 설정하지 않은 경우 iptables가 `XTABLES_LIBDIR`를 해당 디렉터리로 지정하여 실행되며, 이 디렉터리에 `/usr/lib/xtables`로의 심볼릭 링크가 생성됩니다.

## 파일 구성

| 경로 | 설명 |
|---|---|
| `/jffs/fullcone/asus-fullcone-nat1` | 메인 바이너리 |
| `/jffs/fullcone/config.json` | 설정 파일 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.ko` | 커널 모듈 |
| `/jffs/fullcone/xt_ASUS_FULLCONE_NAT1.abi` | ABI 마커 |
| `/jffs/fullcone/xtables/libxt_ASUS_FULLCONE_NAT1.so` | iptables 확장 |
| `/jffs/fullcone/asus-fullcone-nat1.asp` | 관리 페이지 |
| `/jffs/fullcone/asus-fullcone-nat1-webui` | 페이지 마운트 및 상태 스크립트 |
| `/jffs/fullcone/asus-fullcone-nat1-service` | service-event 핸들러 |
| `/www/user/asus_fullcone_nat1_status.json` | WebUI용 상태 JSON |
| `/tmp/asus-fullcone-nat1/` | 런타임 상태, 잠금, 로그, PID, 하트비트, 프로브 캐시 |
| `/proc/asus_fullcone_nat1_mappings` | 커널 매핑 테이블 |

런타임 디렉터리의 파일에는 `monitor.pid`, `monitor.log`, `heartbeat`, `applied.sig`, `last_action.json`, `actions.log`, `upstream.json`, `rule_error`가 포함됩니다.

## 동작 원리

### 커널 데이터 플레인

커널 모듈은 `NFPROTO_IPV4`의 `nat` 테이블에 `ASUS_FULLCONE_NAT1` 타깃을 등록하고 `POSTROUTING` 및 `PREROUTING` 훅과 단일 범위 타깃 정보(`nf_nat_ipv4_multi_range_compat`)를 사용합니다.

- **아웃바운드 UDP:** 내부 소스 `(net, ifindex, local ip/port, zone)`에서 외부 포트로의 매핑을 선택하거나 생성합니다. 원래 포트를 사용할 수 있으면 유지하고, 그렇지 않으면 1024–65535에서 할당한 다음 `nf_nat_setup_info(SRC)`를 적용합니다.
- **인바운드 UDP:** `(net, ifindex, public port, zone)`을 조회하여 로컬 엔드포인트로 DNAT합니다.
- 각 매핑은 원래 conntrack 튜플을 참조합니다. 5초 타이머가 `nf_conntrack_find_get`로 튜플을 정리하며(미확인 conntrack에는 2초 유예 기간 적용), 조회 시에도 필요에 따라 정리합니다. conntrack 노티파이어는 등록되지 않습니다.
- `/proc/asus_fullcone_nat1_mappings`는 매핑 튜플을 한 줄에 하나씩 출력합니다: `<src ip> <src port> <dst ip> <dst port> <public port> <ifindex>`.

### 모듈 ABI 검증

모듈을 로드하기 전에 컨트롤러는 실행 중인 커널 릴리스, 압축 해제된 `/proc/config.gz`의 FNV-1a 지문, `/proc/version`의 FNV-1a 지문을 `xt_ASUS_FULLCONE_NAT1.abi`와 비교합니다. 일치하지 않으면 호환되지 않는 Broadcom 커널 로드를 방지하기 위해 insmod를 거부합니다. `ASUS_FULLCONE_NAT1_ALLOW_UNVERIFIED_MODULE=1`은 디버깅 전용 우회 방법입니다.

### Conntrack 정리 및 STUN

비활성화하거나 범위를 축소할 때 컨트롤러는 `/proc/asus_fullcone_nat1_mappings`의 정확한 튜플로 영향을 받는 UDP conntrack 항목을 삭제하며, proc 인터페이스를 사용할 수 없으면 범위 내 `conntrack -L` 스캔으로 폴백합니다. 업스트림 NAT 탐지는 병렬 STUN 프로브를 사용해 결과를 `PUBLIC`, `NAT1-3`, `NAT`, `NAT4`, `UNKNOWN`으로 분류하고 `upstream.json`에 캐시합니다.

## 제한 사항

- 기본 LAN은 항상 활성화됩니다. 추가 브리지 LAN 서브넷은 명시적으로 추가해야 합니다. 기본 LAN과 같은 서브넷을 쓰는 Guest SSID는 IP/MAC 범위로만 제어할 수 있습니다.
- 듀얼 WAN 환경에서는 현재 활성화된 기본 WAN만 관리합니다.
- `/proc/asus_fullcone_nat1_mappings`를 사용할 수 없으면 정리는 범위 내 UDP conntrack 스캔으로 폴백합니다.
- 업스트림이 CGNAT 환경이면 로컬 Full Cone NAT를 통해 공인 인바운드 접근을 제공할 수 없습니다.

## 문제 해결

먼저 내장 진단 명령을 실행하세요:

```sh
/jffs/fullcone/asus-fullcone-nat1 probe
/jffs/fullcone/asus-fullcone-nat1 doctor
/jffs/fullcone/asus-fullcone-nat1 diagnose
/jffs/fullcone/asus-fullcone-nat1 diag /tmp/nat1-diag.txt
```

진단 번들에는 상태, 설정, 모듈 ABI 정보, NAT 규칙, iptables 타깃 목록, 최근 작업, 작업/모니터 로그 끝부분, 필터링된 `dmesg` 출력이 포함됩니다.

| 증상 | 해결 방법 |
|---|---|
| 모듈 로드 거부 / ABI 불일치 | 라우터의 `/proc/config.gz`와 `/proc/version`을 캡처하고 해당 GPL 소스와 설정으로 다시 빌드하세요. 다른 펌웨어용으로 빌드한 모듈은 배포하지 마세요 |
| `ASUS_FULLCONE_NAT1` 타깃 없음 | 일치하는 `xt_ASUS_FULLCONE_NAT1.ko`와 `libxt_ASUS_FULLCONE_NAT1.so`를 `/jffs/fullcone`와 `/jffs/fullcone/xtables`에 배포하세요 |
| 다른 가속 플러그인과의 충돌 경고 | 이 플러그인을 활성화하기 전에 다른 Full Cone 또는 하드웨어 가속 플러그인을 비활성화하세요 |
| 모니터가 실행 중이 아니거나 워치독 cron 누락 | `asus-fullcone-nat1 watchdog`를 실행하거나 다시 설치한 뒤 `/tmp/asus-fullcone-nat1/monitor.log`를 확인하세요 |
| WAN 전환 후 규칙이 어긋남 | 모니터가 주기적으로 재조정합니다. `reapply`로 즉시 재적용하거나 `recover`로 잔여 규칙을 정리하세요 |
| Asuswrt에서 `scp` 실패 | `sftp-server`가 없을 수 있습니다. SSH 파이프 전송 또는 레거시 `scp`를 사용하세요 |

## 라이선스

- 사용자 공간 프로그램, WebUI, 스크립트: MITNC-1.0(`LICENSE`)
- `kernel/libxt_ASUS_FULLCONE_NAT1.c`(최소 iptables 확장): MITNC-1.0(`LICENSE`)
- `kernel/xt_ASUS_FULLCONE_NAT1.c`(커널 모듈): GPL-2.0(`kernel/LICENSE`)

## 면책 조항

이 프로젝트는 독립적인 커뮤니티 프로젝트이며 ASUSTeK Computer Inc.와 제휴하거나 그 승인을 받지 않았습니다. ASUS, Asuswrt, Asuswrt-Merlin은 각 소유자의 상표 또는 명칭입니다. 사용에 따른 책임은 사용자에게 있습니다. 배포 전에 커널 모듈이 사용 중인 펌웨어와 호환되는지 반드시 확인하세요.
