#!/usr/bin/env python3
import argparse
import os
import re
import subprocess
import sys
import time

from qemu_machine import connect_monitor, firmware

# The BIOS loader only writes to the screen: fixed wait, shorter than the menu countdown.
BIOS_MENU_SECONDS = 25
UEFI_BOOT_LIMIT_SECONDS = 180
# The GRUB menu shows shortly after the firmware banner.
GRUB_MENU_SECONDS = 8
KEY_GAP_SECONDS = 0.15
# The serial port is ttyS0 on a PC, ttyAMA0 on the `virt` ARM machine.
SERIAL_CONSOLE = {"x86_64": "ttyS0", "aarch64": "ttyAMA0"}
KEY_NAMES = {
    " ": "spc", ".": "dot", "=": "equal", "-": "minus", "_": "shift-minus", "/": "slash", ":": "shift-semicolon",
    "@": "shift-2",
}
MONITOR = "monitor.sock"
SERIAL = "serial.log"


def keys_of(text):
    """QEMU monitor key names typing `text` on a US layout."""
    return [KEY_NAMES.get(c) or (f"shift-{c.lower()}" if c.isupper() else c) for c in text]


def serial_text():
    try:
        with open(SERIAL, "rb") as log:
            return log.read().decode("utf-8", "replace")
    except FileNotFoundError:
        return ""


# Printed only when a boot has failed for good: waiting the whole delay would prove nothing more.
DEAD_ENDS = re.compile(
    r"Kernel panic - not syncing"
    r"|\(initramfs\) "
    r"|Could not find the ISO"
    r"|Unable to find a medium containing a live file system"
    r"|No BonkVault partition found"
    r"|You are in emergency mode"
    r"|ERROR: .* device did not show up"
)


def wait_for(pattern, limit, qemu):
    end = time.monotonic() + limit
    while time.monotonic() < end and qemu.poll() is None:
        text = serial_text()
        if re.search(pattern, text):
            return True
        dead_end = DEAD_ENDS.search(text)
        if dead_end:
            print(f"dead end on the serial console: {dead_end.group(0)}", file=sys.stderr)
            return False
        time.sleep(0.5)
    return bool(re.search(pattern, serial_text()))


class Monitor:
    def __init__(self):
        self.sock = connect_monitor(MONITOR)

    def screen(self, name):
        self.sock.sendall(f"screendump {name} -f png\n".encode())
        time.sleep(0.5)

    def keys(self, *names):
        for name in names:
            self.sock.sendall(f"sendkey {name}\n".encode())
            time.sleep(KEY_GAP_SECONDS)


def add_console(monitor, loader, entry, line, console_keys):
    """Official images are silent on the serial console: add the serial console to the kernel line, as a person would in the boot menu."""
    monitor.keys(*["down"] * entry)
    if loader == "grub":
        monitor.keys("e")
        time.sleep(1)
        monitor.keys(*["down"] * line, "end", *console_keys)
        monitor.screen("edit.png")
        monitor.keys("ctrl-x")
    else:
        monitor.keys("e" if loader == "systemd-boot" else "tab")
        time.sleep(1)
        if loader == "systemd-boot":
            monitor.keys("end")
        monitor.keys(*console_keys)
        monitor.screen("edit.png")
        monitor.keys("ret")


def arguments():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("mode", choices=["bios", "uefi", "secureboot"])
    parser.add_argument("loader", choices=["grub", "isolinux", "systemd-boot"])
    parser.add_argument("proof")
    parser.add_argument("workdir")
    parser.add_argument("--entry", type=int, default=0, help="index of the boot menu entry")
    parser.add_argument("--line", type=int, default=3, help="index of the kernel line in the GRUB editor")
    parser.add_argument("--memory", default="2048")
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--wait", type=int, help="seconds before the menu, instead of the default")
    parser.add_argument("--arch", choices=["x86_64", "aarch64"], default="x86_64")
    parser.add_argument("--kernel-args", default="", help="options added to the kernel line")
    return parser.parse_args()


def main():
    args = arguments()

    image = os.path.abspath(args.image)
    os.makedirs(args.workdir, exist_ok=True)
    # Relative paths: Unix socket path length is limited.
    os.chdir(args.workdir)
    for old in (SERIAL, MONITOR):
        if os.path.exists(old):
            os.remove(old)
    native = args.arch == "x86_64"
    accel = ["-enable-kvm", "-cpu", "host"] if native and os.access("/dev/kvm", os.W_OK) else []
    print(f"{args.mode} {args.arch}: acceleration {'KVM' if accel else 'none'}", flush=True)
    qemu = subprocess.Popen(
        [
            f"qemu-system-{args.arch}", *firmware(args.mode, args.arch), *accel,
            "-m", args.memory, "-smp", "2",
            "-display", "none", "-no-reboot", "-serial", f"file:{SERIAL}",
            "-monitor", f"unix:{MONITOR},server,nowait",
            "-drive", f"if=none,id=drive,format=raw,readonly=on,file={image}",
            "-device", "qemu-xhci", "-device", "usb-storage,drive=drive,bootindex=1",
            # The ARM machine has no keyboard of its own: the boot menu is edited through this one.
            *(["-device", "usb-kbd"] if args.arch == "aarch64" else []),
        ],
        stdin=subprocess.DEVNULL,
    )
    try:
        monitor = Monitor()
        if args.mode == "bios":
            time.sleep(args.wait if args.wait is not None else BIOS_MENU_SECONDS)
        else:
            wait_for(r"BdsDxe: starting", UEFI_BOOT_LIMIT_SECONDS, qemu)
            time.sleep(args.wait if args.wait is not None else GRUB_MENU_SECONDS)
        # ARM64 firmware names its serial port to the kernel (SPCR): nothing to add, and no screen to dump.
        if native:
            monitor.screen("menu.png")
            console = f" ignore_loglevel console={SERIAL_CONSOLE[args.arch]} {args.kernel_args}".rstrip()
            add_console(monitor, args.loader, args.entry, args.line, keys_of(console))
        if wait_for(args.proof, args.timeout, qemu):
            monitor.screen("reached.png")
            print(f"OK ({args.mode}): seen on the serial console: {args.proof}")
            return 0
        monitor.screen("failed.png")
        print(f"FAILED ({args.mode}): proof missing: {args.proof}", file=sys.stderr)
        print(serial_text()[-2000:], file=sys.stderr)
        return 1
    finally:
        qemu.kill()
        qemu.wait()


if __name__ == "__main__":
    sys.exit(main())
