"""Exercise SQLite rollback journals through the mounted virtual filesystem."""

from contextlib import closing
import os
from pathlib import Path
import sqlite3
import subprocess
import sys


def open_database(root, name="main.sqlite", read_only=False):
    path = root / name
    address = path.as_uri() + "?mode=ro" if read_only else path
    return closing(sqlite3.connect(address, uri=read_only, timeout=0, isolation_level=None))


def prepare(root):
    for name in ("main.sqlite", "peer.sqlite"):
        with open_database(root, name) as db:
            assert db.execute("PRAGMA journal_mode=DELETE").fetchone() == ("delete",)
            db.execute("CREATE TABLE entries (value INTEGER NOT NULL)")
            db.execute("INSERT INTO entries VALUES (10)")


def verify(root):
    for name in ("main.sqlite", "peer.sqlite"):
        with open_database(root, name, read_only=True) as db:
            assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
            assert db.execute("SELECT value FROM entries").fetchall() == [(30,)]
    assert sorted(path.name for path in root.iterdir()) == ["main.sqlite", "peer.sqlite"]


def blocked(root):
    with open_database(root) as db:
        assert db.execute("SELECT value FROM entries").fetchone() == (10,)
        try:
            db.execute("BEGIN IMMEDIATE")
        except sqlite3.OperationalError as error:
            assert error.sqlite_errorcode == sqlite3.SQLITE_BUSY, error
        else:
            db.execute("ROLLBACK")
            raise AssertionError("another process acquired the writer lock")


def abandon(root):
    with open_database(root) as db:
        db.execute("PRAGMA synchronous=EXTRA")
        db.execute("PRAGMA cache_size=4")
        db.execute("BEGIN IMMEDIATE")
        db.execute("UPDATE entries SET value=99")
        db.execute("CREATE TABLE uncommitted (content BLOB)")
        db.executemany("INSERT INTO uncommitted VALUES (zeroblob(4096))", [()] * 16)
        # Exit without closing the SQLite connection or running its rollback handler.
        os._exit(0)


def check_file_batch(root, holo, archive, output):
    first = root / "one.txt"
    second = root / "two.txt"
    previous = archive.read_bytes()
    with second.open("wb", buffering=0) as other:
        other.write(b"two")
        with first.open("wb", buffering=0) as writer:
            writer.write(b"one")
            assert first.read_bytes() == b"one"
            assert second.read_bytes() == b"two"
            assert archive.read_bytes() == previous
        assert archive.read_bytes() == previous
        os.fsync(other.fileno())
        subprocess.run([holo, "unpack-dir", archive, output], check=True, timeout=20)
        assert (output / first.name).read_bytes() == b"one"
        assert (output / second.name).read_bytes() == b"two"
    first.unlink()
    second.unlink()


def exercise(root, holo, archive, extracted):
    with open_database(root) as db, open_database(root, read_only=True) as reader:
        db.execute("ATTACH DATABASE ? AS peer", (str(root / "peer.sqlite"),))
        for schema in ("main", "peer"):
            assert db.execute(f"PRAGMA {schema}.journal_mode=DELETE").fetchone() == ("delete",)
            db.execute(f"PRAGMA {schema}.synchronous=EXTRA")
        db.execute("BEGIN IMMEDIATE")
        db.execute("UPDATE main.entries SET value=30")
        db.execute("UPDATE peer.entries SET value=30")
        assert (root / "main.sqlite-journal").is_file()
        assert (root / "peer.sqlite-journal").is_file()
        assert db.execute("SELECT value FROM entries").fetchone() == (30,)
        assert reader.execute("SELECT value FROM entries").fetchone() == (10,)
        subprocess.run([sys.executable, __file__, "blocked", root], check=True, timeout=20)

        db.execute("COMMIT")
        assert reader.execute("SELECT value FROM entries").fetchone() == (30,)
        subprocess.run([holo, "unpack-dir", archive, extracted], check=True, timeout=20)
        verify(extracted)

        db.execute("BEGIN IMMEDIATE")
        db.execute("UPDATE main.entries SET value=99")
        db.execute("UPDATE peer.entries SET value=99")
        assert db.execute("SELECT value FROM entries").fetchone() == (99,)
        db.execute("ROLLBACK")
        assert db.execute("SELECT value FROM entries").fetchone() == (30,)
        assert db.execute("SELECT value FROM peer.entries").fetchone() == (30,)

    subprocess.run([sys.executable, __file__, "abandon", root], check=True, timeout=30)
    journal = root / "main.sqlite-journal"
    published_journal = extracted.with_name("published-journal.bin")
    subprocess.run([holo, "extract", archive, journal.name, published_journal], check=True, timeout=20)
    with published_journal.open("rb") as stream:
        assert stream.read(8) == bytes.fromhex("d9d505f920a163d7")
    with open_database(root) as db:
        assert db.execute("SELECT value FROM entries").fetchone() == (30,)
        assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert db.execute("SELECT name FROM sqlite_master WHERE name='uncommitted'").fetchone() is None
    assert not journal.exists()
    check_file_batch(root, holo, archive, extracted.with_name("batch-published"))


if __name__ == "__main__":
    command, root, *arguments = sys.argv[1:]
    root = Path(root).absolute()
    if command == "prepare":
        prepare(root)
    elif command == "exercise":
        exercise(root, *map(Path, arguments))
    elif command == "verify":
        verify(root)
    elif command == "blocked":
        blocked(root)
    elif command == "abandon":
        abandon(root)
    else:
        raise ValueError(f"unknown SQLite test command: {command}")
