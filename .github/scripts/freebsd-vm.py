#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
import argparse
import os
import re
import subprocess
import sys
import threading
import time

MACHINES = {
    "x86_64": ("qemu-system-x86_64", "8192", "host"),
    "i386": ("qemu-system-i386", "3072", "Nehalem"),
}
EXIT = re.compile(r"BONK-EXIT=(\d+)")
PANIC = re.compile(r"^panic: .*$", re.MULTILINE)


class Console:
    def __init__(self, process):
        self.process = process
        self.text = ""
        self.lock = threading.Lock()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while chunk := os.read(self.process.stdout.fileno(), 4096):
            sys.stdout.write(chunk.decode("utf-8", "replace"))
            sys.stdout.flush()
            with self.lock:
                self.text += chunk.decode("utf-8", "replace")

    def wait(self, pattern, limit):
        deadline = time.monotonic() + limit
        while time.monotonic() < deadline:
            with self.lock:
                if panic := PANIC.search(self.text):
                    raise SystemExit(f"the kernel panicked: {panic[0]}")
                found = re.search(pattern, self.text)
                if found:
                    self.text = self.text[found.end():]
                    return found
            if self.process.poll() is not None:
                raise SystemExit(f"the machine stopped before {pattern!r}")
            time.sleep(0.2)
        raise SystemExit(f"{pattern!r} not seen within {limit} s")

    def send(self, line):
        for character in line + "\r":
            self.process.stdin.write(character.encode())
            self.process.stdin.flush()
            time.sleep(0.02)


def command(arguments):
    machine, memory, cpu = MACHINES[arguments.arch]
    line = [
        machine, "-machine", "q35",
        "-m", arguments.memory or memory, "-smp", "4", "-snapshot",
        "-nographic", "-monitor", "none",
        "-nic", "user,model=virtio-net-pci" if arguments.network else "none",
        "-drive", f"file={arguments.image},if=virtio",
        "-drive", f"file={arguments.payload},if=virtio,format=raw,readonly=on",
    ]
    if os.access("/dev/kvm", os.W_OK):
        line += ["-enable-kvm", "-cpu", cpu]
    if arguments.usb:
        line += ["-device", "usb-ehci,id=ehci"]
    for index, disk in enumerate(arguments.usb):
        line += [
            "-drive", f"if=none,id=usb{index},format=raw,snapshot=off,file={disk}",
            "-device", f"usb-storage,bus=ehci.0,drive=usb{index}",
        ]
    return line


def retyped(line, started, console, tries=3):
    for _ in range(tries):
        console.send(line)
        if console.wait(rf"({started})|unknown command", 60)[1]:
            return
    raise SystemExit(f"the loader did not take {line!r} in {tries} tries")


def boot(console, limit):
    console.wait(r"Autoboot in \d+ seconds", limit)
    console.send("3")
    console.wait(r"OK ", 60)
    console.send("set console=comconsole")
    time.sleep(1)
    console.send("")
    console.wait(r"OK ", 30)
    retyped("boot", r"Loading kernel", console)
    console.wait(r"login: ", limit)
    console.send("root")
    console.wait(r"root@[^\n]*[#:] ", 120)


def run(console, script, limit):
    console.send(f"sh -c 'tar -x -f /dev/vtbd1 -C / && sh {script}; echo BONK-EXIT=$?' </dev/null 2>&1 | cat")
    status = int(console.wait(EXIT.pattern + r"\s", limit)[1])
    console.send("poweroff")
    return status


def main():
    parser = argparse.ArgumentParser(
        description="Run a script inside a throwaway FreeBSD virtual machine and exit with its status."
    )
    parser.add_argument("--image", required=True)
    parser.add_argument("--arch", choices=sorted(MACHINES), default="x86_64")
    parser.add_argument("--payload", required=True, help="tar archive, unpacked at / in the machine")
    parser.add_argument("--script", required=True, help="path of the script inside the payload")
    parser.add_argument("--usb", action="append", default=[], help="raw disk attached as a USB key")
    parser.add_argument("--network", action="store_true", help="give the machine a NAT network")
    parser.add_argument("--memory", help="MiB; 8192 for x86_64, 3072 for i386 by default")
    parser.add_argument("--boot-limit", type=int, default=600)
    parser.add_argument("--run-limit", type=int, default=3600)
    arguments = parser.parse_args()
    process = subprocess.Popen(command(arguments), stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    console = Console(process)
    try:
        boot(console, arguments.boot_limit)
        status = run(console, arguments.script, arguments.run_limit)
        process.wait(timeout=180)
    finally:
        if process.poll() is None:
            process.kill()
    sys.exit(status)


if __name__ == "__main__":
    main()
