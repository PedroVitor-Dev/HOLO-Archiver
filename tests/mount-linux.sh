#!/usr/bin/env bash
set -euo pipefail

holo=$(realpath "${1:?pass the compiled HOLO executable}")
work=$(mktemp -d)
mounted="$work/mounted"
pid=''
cleanup() {
    if [[ -n "$pid" ]]; then
        if kill -0 "$pid" 2>/dev/null; then
            kill -TERM "$pid" 2>/dev/null || true
        fi
        wait "$pid" 2>/dev/null || true
    fi
    if mountpoint -q "$mounted"; then
        fusermount3 -u "$mounted" || fusermount -u "$mounted"
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT

mkdir -p "$work/source/docs" "$work/source/empty" "$mounted"
printf 'HOLO FUSE smoke test\n' > "$work/source/docs/Notas.txt"
truncate -s 5G "$work/source/offsets.bin"
printf 'HOLO' | dd of="$work/source/offsets.bin" bs=1 seek=$((4 * 1024**3 + 227)) conv=notrunc status=none
"$holo" pack "$work/source" "$work/test.holo"
before=$(sha256sum "$work/test.holo")

# Keep stdin open without sharing it with the terminal. Closing it initiates the unmount.
mkfifo "$work/control"
exec 3<>"$work/control"
"$holo" mount "$work/test.holo" "$mounted" <"$work/control" 3>&- >"$work/mount.log" 2>&1 &
pid=$!
for ((attempt = 0; attempt < 150; attempt++)); do
    if grep -q '^mounted' "$work/mount.log"; then break; fi
    if ! kill -0 "$pid" 2>/dev/null; then cat "$work/mount.log"; exit 1; fi
    sleep .1
done
cat "$work/mount.log"
mountpoint -q "$mounted"
cmp "$work/source/docs/Notas.txt" "$mounted/docs/Notas.txt"
test -d "$mounted/empty"
test "$(stat -c %s "$mounted/offsets.bin")" = 5368709120
test "$(dd if="$mounted/offsets.bin" bs=1 skip=$((4 * 1024**3 + 227)) count=4 status=none)" = HOLO
test ! -e "$mounted/docs/notas.txt"
if (printf failure > "$mounted/write.txt") 2>/dev/null; then
    echo 'mounted archive accepted a write' >&2
    exit 1
fi
exec 3>&-
wait "$pid"
pid=''
if mountpoint -q "$mounted"; then
    echo 'mount stayed active after EOF' >&2
    exit 1
fi
test "$before" = "$(sha256sum "$work/test.holo")"
