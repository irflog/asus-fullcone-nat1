#!/bin/sh
set -eu

ROOT=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
MODEL=${MODEL:-RT-BE86U}
KERNEL_VER=${KERNEL_VER:-4.19.294}
GPL_VERSION=${GPL_VERSION:-300610239125}
GPL_FILE_MODEL=$(printf '%s' "$MODEL" | tr -- '-' '_')
GPL_URL=${GPL_URL:-https://dlcdnets.asus.com/pub/ASUS/wireless/${MODEL}/GPL_${GPL_FILE_MODEL}_${GPL_VERSION}.zip?model=${MODEL}}
GPL_TREE_REL=${GPL_TREE_REL:-asuswrt/release/src-rt-5.04behnd.4916}
KERNEL_SUBDIR=${KERNEL_SUBDIR:-kernel/linux-4.19}
BCMKERNEL_SUBDIR=${BCMKERNEL_SUBDIR:-kernel/bcmkernel}
PROFILE_DIR_REL=${PROFILE_DIR_REL:-targets/96813GW}
BRCM_CHIP=${BRCM_CHIP:-6813}
ARCH=${ARCH:-arm64}
WORK=${WORK:-$ROOT/.build/gpl-$MODEL}
OUT=${OUT:-$ROOT/dist}
ROUTER_CONFIG=${ROUTER_CONFIG:-$ROOT/kernel/configs/${MODEL}-${KERNEL_VER}.config}
ROUTER_VERSION_FILE=${ROUTER_VERSION_FILE:-$ROOT/kernel/configs/${MODEL}-${KERNEL_VER}.version}

if [ -n "${GPL_SRC_DIR:-}" ]; then
    SRC_BASE=$GPL_SRC_DIR
else
    SRC_BASE="$WORK/$GPL_TREE_REL"
fi

if [ ! -d "$SRC_BASE/$KERNEL_SUBDIR" ]; then
    mkdir -p "$WORK"
    ZIP=${GPL_ZIP:-$WORK/gpl_${MODEL}.zip}
    if [ ! -f "$ZIP" ]; then
        echo "Downloading GPL archive: $GPL_URL"
        curl -fL --retry 3 "$GPL_URL" -o "$ZIP"
    fi
    echo "Extracting required GPL trees..."
    unzip -p "$ZIP" '*.tgz' | tar -xzf - -C "$WORK" \
        "$GPL_TREE_REL/$KERNEL_SUBDIR" \
        "$GPL_TREE_REL/$BCMKERNEL_SUBDIR" \
        "$GPL_TREE_REL/$PROFILE_DIR_REL" \
        asuswrt/release/src/router/fltr
fi

if [ ! -f "$ROUTER_CONFIG" ]; then
    echo "ERROR: router kernel config not found: $ROUTER_CONFIG" >&2
    echo "Capture it with: ssh router 'cat /proc/config.gz' | gzip -dc > $ROUTER_CONFIG" >&2
    exit 1
fi

ln -sfn ../src/router "$SRC_BASE/router"
mkdir -p "$SRC_BASE/bcmdrivers" "$SRC_BASE/shared"
[ -f "$SRC_BASE/bcmdrivers/Kconfig.autogen" ] || : > "$SRC_BASE/bcmdrivers/Kconfig.autogen"
KCONFIG="$SRC_BASE/$BCMKERNEL_SUBDIR/Kconfig.bcm_kf"
KCONFIG_SRC="Kconfig.bcm_kf.${KERNEL_VER}"
if ! grep -q "$KCONFIG_SRC" "$KCONFIG" 2>/dev/null; then
    echo "source \"../bcmkernel/$KCONFIG_SRC\"" > "$KCONFIG"
fi

KERNEL_DIR="$SRC_BASE/$KERNEL_SUBDIR"
cp "$ROUTER_CONFIG" "$KERNEL_DIR/.config"

export BCM_KF=y
export PROFILE_DIR="$SRC_BASE/$PROFILE_DIR_REL"
export BUILD_DIR="$SRC_BASE"
export SHARED_DIR="$SRC_BASE/shared"
export KERNEL_DIR
export PROJECT_DIR="$SRC_BASE"
export BRCM_CHIP
export BUILD_NAME="$MODEL"

echo "Preparing kernel headers..."
make -C "$KERNEL_DIR" ARCH="$ARCH" olddefconfig >/dev/null
make -C "$KERNEL_DIR" ARCH="$ARCH" modules_prepare >/dev/null

BUILD_MOD="$WORK/module-build"
rm -rf "$BUILD_MOD"
mkdir -p "$BUILD_MOD" "$OUT"
cp "$ROOT/kernel/xt_ASUS_FULLCONE_NAT1.c" "$ROOT/kernel/Makefile" "$BUILD_MOD/"

echo "Building xt_ASUS_FULLCONE_NAT1.ko..."
make -C "$BUILD_MOD" KDIR="$KERNEL_DIR" ARCH="$ARCH" KBUILD_MODPOST_WARN=1 modules
cp "$BUILD_MOD/xt_ASUS_FULLCONE_NAT1.ko" "$OUT/xt_ASUS_FULLCONE_NAT1.ko"

fnv_hex() {
    if command -v python3 >/dev/null 2>&1; then
        python3 - "$1" <<'PY'
import sys
h = 0xcbf29ce484222325
with open(sys.argv[1], 'rb') as f:
    for b in f.read():
        h ^= b
        h = (h * 0x100000001b3) & 0xffffffffffffffff
print(f"{h:016x}")
PY
        return
    fi
    if command -v cc >/dev/null 2>&1; then
        tmpc="$WORK/fnv.c"
        tmpb="$WORK/fnv"
        cat > "$tmpc" <<'C'
#include <stdio.h>
#include <stdint.h>
int main(int argc, char **argv) {
    FILE *f = fopen(argv[1], "rb");
    uint64_t h = 14695981039346656037ULL;
    unsigned char buf[4096];
    size_t n;
    if (!f) return 1;
    while ((n = fread(buf, 1, sizeof(buf), f)) > 0)
        for (size_t i = 0; i < n; i++) { h ^= buf[i]; h *= 1099511628211ULL; }
    fclose(f);
    printf("%016llx\n", (unsigned long long)h);
    return 0;
}
C
        cc -O2 "$tmpc" -o "$tmpb"
        "$tmpb" "$1"
        return
    fi
    echo "ERROR: need python3 or cc to compute fingerprints" >&2
    exit 1
}

KERNEL_RELEASE=$(awk '/^VERSION =/{v=$3} /^PATCHLEVEL =/{p=$3} /^SUBLEVEL =/{s=$3} END{print v"."p"."s}' "$KERNEL_DIR/Makefile")
CONFIG_FNV=$(fnv_hex "$ROUTER_CONFIG")
VERSION_FNV=
if [ -f "$ROUTER_VERSION_FILE" ]; then
    VERSION_FNV=$(fnv_hex "$ROUTER_VERSION_FILE")
elif [ -z "${ALLOW_MISSING_VERSION_FINGERPRINT:-}" ]; then
    echo "ERROR: router version file not found: $ROUTER_VERSION_FILE" >&2
    echo "Capture it with: ssh router 'cat /proc/version' > $ROUTER_VERSION_FILE" >&2
    exit 1
fi
{
    printf 'kernel=%s\n' "$KERNEL_RELEASE"
    printf 'config_fnv=%s\n' "$CONFIG_FNV"
    [ -n "$VERSION_FNV" ] && printf 'version_fnv=%s\n' "$VERSION_FNV"
} > "$OUT/xt_ASUS_FULLCONE_NAT1.abi"
echo "Built:"
echo "  $OUT/xt_ASUS_FULLCONE_NAT1.ko"
echo "  $OUT/xt_ASUS_FULLCONE_NAT1.abi (kernel=$KERNEL_RELEASE config_fnv=$CONFIG_FNV version_fnv=$VERSION_FNV)"
