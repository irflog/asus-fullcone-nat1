#!/bin/sh
set -eu

ROOT=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
WORK=${WORK:-$ROOT/.build}
OUT=${OUT:-$ROOT/dist}
CLANG=${CLANG:-clang}
IPTABLES_VERSION=${IPTABLES_VERSION:-1.4.15}
IPTABLES_URL=${IPTABLES_URL:-https://ftp.netfilter.org/pub/iptables/iptables-${IPTABLES_VERSION}.tar.bz2}
IPTABLES_TAR=${IPTABLES_TAR:-$WORK/iptables-${IPTABLES_VERSION}.tar.bz2}
IPTABLES_DIR=${IPTABLES_DIR:-$WORK/iptables-${IPTABLES_VERSION}}
XTABLES_H=${XTABLES_H:-$WORK/xtables.h}
ARMEL_INCLUDE=${ARMEL_INCLUDE:-$WORK/armel-headers/usr/arm-linux-gnueabi/include}

command -v "$CLANG" >/dev/null 2>&1 || { echo "ERROR: clang not found: $CLANG" >&2; exit 1; }
mkdir -p "$WORK" "$OUT"

if [ ! -f "$XTABLES_H" ]; then
    if [ ! -f "$IPTABLES_DIR/include/xtables.h.in" ]; then
        if [ ! -f "$IPTABLES_TAR" ]; then
            echo "Downloading iptables $IPTABLES_VERSION..."
            curl -fL --retry 3 "$IPTABLES_URL" -o "$IPTABLES_TAR"
        fi
        mkdir -p "$IPTABLES_DIR"
        tar -xjf "$IPTABLES_TAR" -C "$IPTABLES_DIR" --strip-components=1
    fi
    sed 's/@libxtables_vmajor@/7/g' "$IPTABLES_DIR/include/xtables.h.in" > "$XTABLES_H"
fi

if [ ! -f "$ARMEL_INCLUDE/stdio.h" ]; then
    echo "Preparing armel cross headers from Debian packages..."
    DEBS="$WORK/armel-debs"
    mkdir -p "$DEBS"
    if command -v apt-get >/dev/null 2>&1 && command -v dpkg-deb >/dev/null 2>&1; then
        (cd "$DEBS" && apt-get download libc6-dev-armel-cross linux-libc-dev-armel-cross)
        for deb in "$DEBS"/*.deb; do dpkg-deb -x "$deb" "$DEBS/root"; done
        ARMEL_INCLUDE="$DEBS/root/usr/arm-linux-gnueabi/include"
    else
        echo "ERROR: armel headers not found and apt-get/dpkg-deb unavailable." >&2
        echo "Set ARMEL_INCLUDE to a directory containing stdio.h, netinet/in.h and linux/ headers." >&2
        exit 1
    fi
fi

RESOURCE_INC=${CLANG_RESOURCE_INCLUDE:-$("$CLANG" --print-resource-dir)/include}
LLD=${LLD:-}
if [ -z "$LLD" ]; then
    if [ -z "${RUST_LLD:-}" ]; then
        RUST_LLD=$(find "${HOME:-/root}/.rustup" /usr/local /usr -name rust-lld 2>/dev/null | head -n 1 || true)
    fi
    if [ -n "${RUST_LLD:-}" ] && [ -x "$RUST_LLD" ]; then
        LLD=$RUST_LLD
    elif command -v ld.lld >/dev/null 2>&1; then
        LLD=ld.lld
    elif [ -n "${RUST_LLD:-}" ]; then
        LLD=$RUST_LLD
    else
        LLD=ld.lld
    fi
fi

OBJ="$OUT/libxt_ASUS_FULLCONE_NAT1.o"
SO="$OUT/libxt_ASUS_FULLCONE_NAT1.so"
INCLUDE_XT=$(dirname "$XTABLES_H")

echo "Compiling libxt_ASUS_FULLCONE_NAT1.c..."
"$CLANG" --target=armv7a-linux-gnueabi -mfloat-abi=soft -march=armv7-a \
    -O2 -fPIC -fno-stack-protector -nostdinc \
    -I "$INCLUDE_XT" \
    -isystem "$RESOURCE_INC" \
    -isystem "$ARMEL_INCLUDE" \
    -c "$ROOT/kernel/libxt_ASUS_FULLCONE_NAT1.c" -o "$OBJ"

if ! command -v "$LLD" >/dev/null 2>&1 && [ ! -x "$LLD" ]; then
    echo "ERROR: linker not found: $LLD (set LLD or install ld.lld)" >&2
    exit 1
fi
case "$LLD" in
    *rust-lld*) "$LLD" -flavor gnu -shared -o "$SO" "$OBJ" ;;
    *) "$LLD" -shared -o "$SO" "$OBJ" ;;
esac
echo "Built: $SO"
