#!/usr/bin/env python3
"""Build the local release and start atlas serve with feedback before Cargo runs."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parent.parent


def run_step(label, command, output=None):
    print(label, flush=True)
    started = time.monotonic()
    with subprocess.Popen(command, cwd=ROOT, stdout=output) as process:
        while True:
            try:
                code = process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                seconds = int(time.monotonic() - started)
                print(f"  {seconds}s elapsed · {label} (PID {process.pid})", flush=True)
                continue
            if code:
                print(f"{label} failed (exit {code}).", file=sys.stderr)
                raise SystemExit(code if code > 0 else 128 - code)
            return


def direct_cargo():
    # Ask Rustup for the toolchain selected for this checkout. Do not invoke
    # the cargo shim on PATH, even for the version check.
    with tempfile.TemporaryFile(mode="w+", encoding="utf-8") as output:
        run_step("Locating Cargo with rustup", ["rustup", "which", "cargo"], output)
        output.seek(0)
        cargo = Path(output.read().strip())
    if not cargo.is_absolute() or not cargo.is_file():
        raise SystemExit("rustup did not report an installed Cargo executable.")
    os.environ["PATH"] = str(cargo.parent) + os.pathsep + os.environ.get("PATH", "")
    for key in ("CARGO", "RUSTC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        os.environ.pop(key, None)
    return str(cargo)


def release_binary(cargo, direct):
    # Cargo knows the actual executable path, including custom target directories.
    # Keep diagnostics on the terminal and only capture its machine-readable output.
    with tempfile.TemporaryFile(mode="w+", encoding="utf-8") as messages:
        command = [
            cargo, "build", "--release", "--locked", "-p", "rosetta-cli",
            "--bin", "rosetta", "--message-format=json-render-diagnostics",
        ]
        if direct:
            command.extend(["--jobs", "2"])
        run_step("Building Rosetta in release mode", command, messages)
        messages.seek(0)
        for line in messages:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                print(line, end="", file=sys.stderr)
                continue
            if (event.get("reason") == "compiler-artifact"
                    and event["target"]["name"] == "rosetta"
                    and event["target"]["kind"] == ["bin"]
                    and event.get("executable")):
                return event["executable"]
    raise SystemExit("Cargo finished without reporting a Rosetta executable.")


def main():
    print(f"Starting Rosetta from {ROOT}", flush=True)
    args = sys.argv[1:]
    direct = args[:1] == ["--direct"]
    if direct:
        args.pop(0)
    cargo = direct_cargo() if direct else shutil.which("cargo")
    if not cargo:
        raise SystemExit("Cargo is missing from PATH. Install Rust and reopen the terminal.")
    run_step(f"Checking Cargo at {cargo}", [cargo, "--version"])
    run_step("Checking the Rust compiler", ["rustc", "--version"])
    binary = release_binary(cargo, direct)
    print(f"Starting the atlas server using {binary}", flush=True)
    # Keep the caller's directory for relative repository paths and let the
    # server receive Ctrl-C directly.
    os.execv(binary, [binary, "atlas", "serve", *args])


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        raise SystemExit(130)
    except OSError as error:
        raise SystemExit(str(error))
