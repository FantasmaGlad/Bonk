#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
import io
import json
import shlex
import subprocess
import sys
import tarfile
from pathlib import Path

RUNNER = "bonk-tests/run.sh"
USER = "bonk"


def executables(messages):
    tests, programs = [], []
    for line in Path(messages).read_text().splitlines():
        message = json.loads(line)
        if message.get("reason") != "compiler-artifact" or not message.get("executable"):
            continue
        executable = Path(message["executable"])
        if message["profile"]["test"]:
            tests.append((Path(message["manifest_path"]).parent, executable))
        else:
            programs.append(executable)
    if not tests:
        raise SystemExit(f"{messages}: no test executable")
    return tests, programs


def toplevel():
    return Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip())


def sources(root):
    names = subprocess.run(["git", "-C", root, "ls-files", "-z"], capture_output=True, text=True, check=True).stdout
    return [root / name for name in names.split("\0") if name and (root / name).is_file()]


def runner(found, root):
    lines = [
        "#!/bin/sh",
        "failed=0",
        f"pw useradd {USER} -m -s /bin/sh",
        f"chown -R {USER} {shlex.quote(str(root))}",
    ]
    for package, executable in found:
        command = shlex.quote(f"cd {shlex.quote(str(package))} && {shlex.quote(str(executable))}")
        lines.append(f"su {USER} -c {command} || {{ echo \"FAILED {executable.name}\"; failed=1; }}")
    lines.append("exit $failed")
    return ("\n".join(lines) + "\n").encode()


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: freebsd-tests.py <cargo JSON messages> <archive>")
    found, programs = executables(sys.argv[1])
    with tarfile.open(sys.argv[2], "w", format=tarfile.PAX_FORMAT) as archive:
        root = toplevel()
        for path in sources(root) + programs + [executable for _, executable in found]:
            archive.add(path, arcname=str(path).lstrip("/"), recursive=False)
        script = runner(found, root)
        entry = tarfile.TarInfo(RUNNER)
        entry.size = len(script)
        entry.mode = 0o755
        archive.addfile(entry, io.BytesIO(script))
    print(f"{len(found)} test executables packed into {sys.argv[2]}")


if __name__ == "__main__":
    main()
