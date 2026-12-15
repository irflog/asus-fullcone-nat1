#!/bin/sh
set -eu

if [ $# -lt 1 ]; then
    echo "Usage: $0 <ssh-host> [artifact-dir]" >&2
    echo "Example: $0 admin@192.168.50.1 dist" >&2
    exit 1
fi

HOST=$1
ROOT=$(unset CDPATH; cd -- "$(dirname -- "$0")/.." && pwd)
DIST=${2:-$ROOT/dist}
ASUS_FULLCONE_NAT1_BIN=${ASUS_FULLCONE_NAT1_BIN:-$ROOT/target/release/asus-fullcone-nat1}

[ -f "$ASUS_FULLCONE_NAT1_BIN" ] || { echo "ERROR: asus-fullcone-nat1 binary not found: $ASUS_FULLCONE_NAT1_BIN" >&2; exit 1; }

STAGE=/tmp/asus-fullcone-nat1-deploy

upload_file() {
    src=$1
    name=$2
    # Use the SSH channel directly: stock Asuswrt may not ship sftp-server for scp.
    ssh "$HOST" "cat > '$STAGE/$name'" < "$src"
}

ssh "$HOST" "rm -rf '$STAGE' && mkdir -p '$STAGE'"
upload_file "$ASUS_FULLCONE_NAT1_BIN" asus-fullcone-nat1
if [ -d "$DIST" ]; then
    for f in xt_ASUS_FULLCONE_NAT1.ko xt_ASUS_FULLCONE_NAT1.abi libxt_ASUS_FULLCONE_NAT1.so; do
        [ -f "$DIST/$f" ] || continue
        upload_file "$DIST/$f" "$f"
    done
fi
ssh "$HOST" "chmod +x '$STAGE/asus-fullcone-nat1' && '$STAGE/asus-fullcone-nat1' install && rm -rf '$STAGE'"
