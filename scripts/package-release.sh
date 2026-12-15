#!/bin/sh
set -eu

ROOT=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
OUTDIR=${1:-$ROOT/release}
ASUS_FULLCONE_NAT1_BIN=${ASUS_FULLCONE_NAT1_BIN:-$ROOT/target/release/asus-fullcone-nat1}
DIST_DIR=${DIST_DIR:-$ROOT/dist}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)
[ -n "$VERSION" ] || { echo "ERROR: cannot determine version from Cargo.toml" >&2; exit 1; }
[ -f "$ASUS_FULLCONE_NAT1_BIN" ] || { echo "ERROR: asus-fullcone-nat1 binary not found: $ASUS_FULLCONE_NAT1_BIN" >&2; exit 1; }

STAGE="$OUTDIR/asus-fullcone-nat1-$VERSION"
rm -rf "$STAGE"
mkdir -p "$STAGE/scripts" "$STAGE/router-ui" "$STAGE/kernel/configs" "$STAGE/dist"
cp "$ASUS_FULLCONE_NAT1_BIN" "$STAGE/asus-fullcone-nat1"
chmod 755 "$STAGE/asus-fullcone-nat1"
cp "$ROOT"/README*.md "$ROOT/LICENSE" "$STAGE/"
cp "$ROOT"/scripts/*.sh "$STAGE/scripts/"
cp "$ROOT"/router-ui/* "$STAGE/router-ui/"
if [ -d "$ROOT/assets" ]; then
    cp -R "$ROOT/assets" "$STAGE/assets"
fi
cp "$ROOT"/kernel/xt_ASUS_FULLCONE_NAT1.c "$ROOT"/kernel/libxt_ASUS_FULLCONE_NAT1.c \
   "$ROOT"/kernel/Makefile "$ROOT"/kernel/LICENSE "$STAGE/kernel/"
cp "$ROOT"/kernel/configs/* "$STAGE/kernel/configs/"
if [ -d "$DIST_DIR" ]; then
    for f in xt_ASUS_FULLCONE_NAT1.ko xt_ASUS_FULLCONE_NAT1.abi libxt_ASUS_FULLCONE_NAT1.so; do
        [ -f "$DIST_DIR/$f" ] && cp "$DIST_DIR/$f" "$STAGE/dist/"
    done
fi

TARBALL="$OUTDIR/asus-fullcone-nat1-$VERSION.tar.gz"
tar -czf "$TARBALL" -C "$OUTDIR" "asus-fullcone-nat1-$VERSION"
if command -v sha256sum >/dev/null 2>&1; then
    (cd "$OUTDIR" && sha256sum "asus-fullcone-nat1-$VERSION.tar.gz" > "asus-fullcone-nat1-$VERSION.tar.gz.sha256")
else
    (cd "$OUTDIR" && shasum -a 256 "asus-fullcone-nat1-$VERSION.tar.gz" > "asus-fullcone-nat1-$VERSION.tar.gz.sha256")
fi
rm -rf "$STAGE"
echo "Created:"
echo "  $TARBALL"
echo "  $TARBALL.sha256"
