#!/usr/bin/env bash
set -euo pipefail

holo=$(realpath "${1:?pass the compiled HOLO executable}")
tests=$(cd -- "$(dirname -- "$0")" && pwd)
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

await_mount() {
    local log=$1
    for ((attempt = 0; attempt < 150; attempt++)); do
        if grep -q '^mounted' "$log"; then break; fi
        if ! kill -0 "$pid" 2>/dev/null; then cat "$log"; exit 1; fi
        sleep .1
    done
    mountpoint -q "$mounted"
}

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
await_mount "$work/mount.log"
cat "$work/mount.log"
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

mkdir "$work/edit"
printf '0123456789' > "$work/edit/original.txt"
"$holo" pack "$work/edit" "$work/edit.holo"
exec 3<>"$work/control"
"$holo" mount "$work/edit.holo" "$mounted" --write <"$work/control" 3>&- >"$work/edit.log" 2>&1 &
pid=$!
await_mount "$work/edit.log"
python3 - "$mounted" "$holo" "$work" <<'PY'
import os
from pathlib import Path
import subprocess
import sys

mount, holo, work = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3])
original = mount / 'original.txt'
with original.open('r+b', buffering=0) as stream:
    fd = stream.fileno()
    assert os.pwrite(fd, b'HOLO', 3) == 4
    os.ftruncate(fd, 16)
    assert os.pread(fd, 1, 15) == bytes(1)
    os.ftruncate(fd, 9)
    os.fsync(fd)
    extracted = work / 'flushed.txt'
    subprocess.run([holo, 'extract', work / 'edit.holo', 'original.txt', extracted], check=True)
    assert extracted.read_bytes() == b'012HOLO78'
    (mount / 'new').mkdir()
    saving = mount / 'new' / 'save.tmp'
    saving.write_bytes(b'saved through rename')
    os.replace(saving, original)
    assert not saving.exists()
    assert original.read_bytes() == b'saved through rename'
    assert os.pread(fd, 9, 0) == b'012HOLO78'
    (mount / 'new' / 'other.txt').write_bytes(b'new entry')
PY
python3 -I "$tests/mount-concurrent.py" exercise "$mounted" "$holo" "$work/edit.holo" "$work"
exec 3>&-
wait "$pid"
pid=''
if mountpoint -q "$mounted"; then
    echo 'writable mount stayed active after EOF' >&2
    exit 1
fi
"$holo" verify "$work/edit.holo"
exec 3<>"$work/control"
"$holo" mount "$work/edit.holo" "$mounted" <"$work/control" 3>&- >"$work/remount.log" 2>&1 &
pid=$!
await_mount "$work/remount.log"
test "$(cat "$mounted/original.txt")" = 'saved through rename'
test "$(cat "$mounted/new/other.txt")" = 'new entry'
python3 -I "$tests/mount-concurrent.py" verify "$mounted"
exec 3>&-
wait "$pid"
pid=''

mkdir "$work/sqlite"
python3 -I "$tests/mount-sqlite.py" prepare "$work/sqlite"
"$holo" pack "$work/sqlite" "$work/sqlite.holo"
exec 3<>"$work/control"
"$holo" mount "$work/sqlite.holo" "$mounted" --write <"$work/control" 3>&- >"$work/sqlite.log" 2>&1 &
pid=$!
await_mount "$work/sqlite.log"
python3 -I "$tests/mount-sqlite.py" exercise "$mounted" "$holo" "$work/sqlite.holo" "$work/sqlite-published"
exec 3>&-
wait "$pid"
pid=''
"$holo" verify "$work/sqlite.holo"
exec 3<>"$work/control"
"$holo" mount "$work/sqlite.holo" "$mounted" <"$work/control" 3>&- >"$work/sqlite-remount.log" 2>&1 &
pid=$!
await_mount "$work/sqlite-remount.log"
python3 -I "$tests/mount-sqlite.py" verify "$mounted"
exec 3>&-
wait "$pid"
pid=''
