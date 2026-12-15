#!/bin/sh
set -eu

REPO=${ASUS_FULLCONE_NAT1_REPO:-irflog/asus-fullcone-nat1}
VERSION=${ASUS_FULLCONE_NAT1_VERSION:-}
URL=${ASUS_FULLCONE_NAT1_URL:-}
TARBALL=${ASUS_FULLCONE_NAT1_TARBALL:-}
WORK=
STAGE=

cleanup() {
    if [ -n "${STAGE:-}" ]; then
        rm -rf "$STAGE"
    fi
    if [ -n "${WORK:-}" ]; then
        rm -rf "$WORK"
    fi
}
trap cleanup EXIT INT TERM HUP

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

have_cmd() {
    _cmd=$1
    _old_ifs=$IFS
    IFS=:
    # shellcheck disable=SC2086
    for _dir in ${PATH:-}; do
        if [ -n "$_dir" ] && [ -x "$_dir/$_cmd" ]; then
            IFS=$_old_ifs
            return 0
        fi
    done
    IFS=$_old_ifs
    return 1
}

is_root() {
    if [ -r /proc/self/status ]; then
        uid=$(sed -n 's/^Uid:[[:space:]]*\([0-9][0-9]*\).*/\1/p' /proc/self/status | head -n 1)
        if [ "$uid" = "0" ]; then
            return 0
        fi
    fi
    [ "$(id -u 2>/dev/null || echo x)" = "0" ]
}

fetch() {
    url=$1
    out=$2
    if have_cmd curl; then
        curl -fsSL --retry 3 -H 'User-Agent: asus-fullcone-nat1-installer' "$url" -o "$out"
    elif have_cmd wget; then
        wget -q -O "$out" "$url"
    else
        fail "curl or wget is required"
    fi
}

is_root || fail "run this installer as root (router admin SSH session)"

WORK="/tmp/asus-fullcone-nat1-online.$$"
STAGE="$WORK/stage"
mkdir -p "$STAGE" "$WORK/pkg"

if [ -n "$TARBALL" ]; then
    [ -f "$TARBALL" ] || fail "tarball not found: $TARBALL"
    cp "$TARBALL" "$WORK/package.tar.gz"
else
    if [ -z "$URL" ]; then
        if [ -n "$VERSION" ]; then
            api="https://api.github.com/repos/$REPO/releases/tags/$VERSION"
        else
            api="https://api.github.com/repos/$REPO/releases/latest"
        fi
        have_cmd curl || fail "curl is required to query GitHub releases"
        meta=$(curl -fsSL --retry 3 \
            -H 'Accept: application/vnd.github+json' \
            -H 'User-Agent: asus-fullcone-nat1-installer' "$api") \
            || fail "failed to query release metadata: $api"
        URL=$(printf '%s\n' "$meta" | tr ',' '\n' \
            | sed -n 's/.*"browser_download_url"[[:space:]]*:[[:space:]]*"\([^"]*\.tar\.gz\)".*/\1/p' \
            | head -n 1)
        case "$URL" in
            https://*) ;;
            *) fail "no release tarball asset found for $REPO${VERSION:+ release $VERSION}" ;;
        esac
    fi
    echo "Downloading: $URL"
    fetch "$URL" "$WORK/package.tar.gz"

    if [ -z "${ASUS_FULLCONE_NAT1_SKIP_SHA256:-}" ] && fetch "$URL.sha256" "$WORK/package.sha256" 2>/dev/null; then
        expected=$(awk '{print $1}' "$WORK/package.sha256" | head -n 1)
        if [ -n "$expected" ] && have_cmd sha256sum; then
            actual=$(sha256sum "$WORK/package.tar.gz" | awk '{print $1}')
            [ "$actual" = "$expected" ] || fail "sha256 verification failed"
        fi
    fi
fi

tar -xzf "$WORK/package.tar.gz" -C "$WORK/pkg" || fail "failed to extract release tarball"
BIN=$(find "$WORK/pkg" -name asus-fullcone-nat1 | head -n 1)
[ -n "$BIN" ] || fail "asus-fullcone-nat1 binary not found in release tarball"
cp "$BIN" "$STAGE/asus-fullcone-nat1"
chmod +x "$STAGE/asus-fullcone-nat1"
for f in xt_ASUS_FULLCONE_NAT1.ko xt_ASUS_FULLCONE_NAT1.abi libxt_ASUS_FULLCONE_NAT1.so; do
    src=$(find "$WORK/pkg" -name "$f" | head -n 1)
    if [ -n "$src" ]; then
        cp "$src" "$STAGE/$f"
    fi
done

"$STAGE/asus-fullcone-nat1" version
"$STAGE/asus-fullcone-nat1" install
if [ -z "${ASUS_FULLCONE_NAT1_NO_ENABLE:-}" ]; then
    "$STAGE/asus-fullcone-nat1" enable
fi
echo "One-click installation completed."
