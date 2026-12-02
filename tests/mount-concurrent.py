"""Exercise overlapping application lifetimes and filesystem writes on a real mount."""

from pathlib import Path
import os
import subprocess
import sys
import time

BLOCK = 4096
BLOCKS = 32
GIT_CONTENT = bytes(range(256)) * 16


def signal(directory, name):
    (directory / name).touch()


def await_signals(directory, names, writers=()):
    names = [directory / name for name in names]
    deadline = time.monotonic() + 30
    while not all(name.is_file() for name in names):
        if any(writer.poll() is not None for writer in writers):
            raise AssertionError("a writer exited before completing its phase")
        if time.monotonic() >= deadline:
            raise TimeoutError(f"waiting for {names}")
        time.sleep(0.02)


def block(index):
    return bytes([index + 1]) * BLOCK


def contents():
    return b"".join(block(index) for index in range(BLOCKS))


def writer(path, control, rank):
    with path.open("r+b", buffering=0) as stream:
        signal(control, f"ready-{rank}")
        await_signals(control, ["write"])
        for index in range(rank, BLOCKS, 2):
            stream.seek(index * BLOCK)
            assert stream.write(block(index)) == BLOCK
            time.sleep(0.002)
        signal(control, f"written-{rank}")
        if rank == 0:
            await_signals(control, ["publish"])
            os.fsync(stream.fileno())
            signal(control, "published")
        await_signals(control, ["close"])


def exercise(root, holo, archive, work):
    path = root / "concurrent.bin"
    control = work / "writer-control"
    control.mkdir()
    initial = bytes(BLOCK * BLOCKS)
    with path.open("wb", buffering=0) as stream:
        assert stream.write(initial) == len(initial)
        os.fsync(stream.fileno())
    competing_patch = work / "competing-patch.bin"
    competing_patch.write_bytes(b"blocked")
    contender = subprocess.run(
        [holo, "patch-entry", archive, path.name, "0", competing_patch],
        capture_output=True, timeout=20,
    )
    assert contender.returncode != 0, "another HOLO process acquired the archive writer lock"
    writers = []
    try:
        for rank in range(2):
            writers.append(subprocess.Popen([sys.executable, __file__, "writer", path, control, str(rank)]))
        await_signals(control, ["ready-0", "ready-1"], writers)
        signal(control, "write")
        await_signals(control, ["written-0", "written-1"], writers)
        assert path.read_bytes() == contents()

        old = work / "before-publish.bin"
        subprocess.run([holo, "extract", archive, path.name, old], check=True, timeout=20)
        assert old.read_bytes() == initial
        signal(control, "publish")
        await_signals(control, ["published"], writers)
        new = work / "after-publish.bin"
        subprocess.run([holo, "extract", archive, path.name, new], check=True, timeout=20)
        assert new.read_bytes() == contents()
        signal(control, "close")
        for process in writers:
            assert process.wait(timeout=15) == 0
    finally:
        for process in writers:
            if process.poll() is None:
                process.kill()
            process.wait(timeout=10)

    repo = root / "git-probe"
    repo.mkdir()
    git(repo, "init", "--quiet", "--initial-branch=main", "--template=")
    (repo / "tracked.bin").write_bytes(GIT_CONTENT)
    git(repo, "add", "tracked.bin")
    git(repo, "commit", "--quiet", "-m", "Validate mounted archive writes")


def git(repo, *args):
    env = os.environ.copy()
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_OPTIONAL_LOCKS="0")
    return subprocess.run(
        ["git", "-C", repo, "-c", "core.autocrlf=false", "-c", "user.name=HOLO Test",
         "-c", "user.email=holo@example.invalid", "-c", "commit.gpgsign=false", *args],
        env=env, check=True, stdout=subprocess.PIPE, timeout=25,
    ).stdout


def verify(root):
    assert (root / "concurrent.bin").read_bytes() == contents()
    repo = root / "git-probe"
    assert git(repo, "cat-file", "blob", "HEAD:tracked.bin") == GIT_CONTENT
    assert (repo / "tracked.bin").read_bytes() == GIT_CONTENT
    assert git(repo, "status", "--porcelain") == b""


if __name__ == "__main__":
    command, root, *args = sys.argv[1:]
    root = Path(root).absolute()
    if command == "writer":
        writer(root, Path(args[0]), int(args[1]))
    elif command == "exercise":
        exercise(root, *map(Path, args))
    elif command == "verify":
        verify(root)
    else:
        raise ValueError(f"unknown mount test command: {command}")
