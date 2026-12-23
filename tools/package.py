"""Assemble a candidate, then test the extracted CLI away from this checkout."""

import hashlib
import json
import os
import platform
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

target = os.environ["TARGET"]
machine = platform.machine().lower()
arch = {"arm64": "aarch64", "amd64": "x86_64"}.get(machine, machine)
system = platform.system().lower()
if target.split("-")[0] != arch or system not in target.split("-"):
    raise SystemExit(f"Native runner required for {target}, found {system} {machine}")
print(f"Testing {target} on {system} {machine}")
version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
windows = "windows" in target
name = "fake-repro.exe" if windows else "fake-repro"
binary = Path("target", target, "release", name)
if windows:
    # Windows ARM64 can run an x64 executable under emulation. Verify the PE
    # machine field so a mislabeled archive cannot pass by running that way.
    with binary.open("rb") as stream:
        stream.seek(0x3C)
        stream.seek(int.from_bytes(stream.read(4), "little"))
        machine_id = {"aarch64": 0xAA64, "x86_64": 0x8664}[arch]
        if stream.read(6) != b"PE\0\0" + machine_id.to_bytes(2, "little"):
            raise SystemExit(f"Executable architecture does not match {target}")
files = {
    name: binary,
    "LICENSE": Path("LICENSE"),
    "README.md": Path("docs/binary.md"),
    "SECURITY.md": Path("SECURITY.md"),
}
folder = Path("dist")
folder.mkdir(exist_ok=True)
base = f"fake-repro-{version}-{target}"
archive = folder / (base + (".zip" if windows else ".tar.gz"))
with tempfile.TemporaryDirectory() as tmp:
    if windows:
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for entry, path in files.items():
                z.write(path, entry)
        with zipfile.ZipFile(archive) as z:
            z.extractall(tmp)
    else:
        with tarfile.open(archive, "w:gz") as tar:
            for entry, path in files.items():
                tar.add(path, arcname=entry)
        with tarfile.open(archive) as tar:
            tar.extractall(tmp, filter="data")
    exe = Path(tmp, name)
    if any(
        Path(tmp, entry).read_bytes() != source.read_bytes() for entry, source in files.items()
    ):
        raise SystemExit("Archive verification failed")
    reported = subprocess.check_output([exe, "--version"], cwd=tmp, text=True).strip()
    if reported != f"fake-repro {version}":
        raise SystemExit("Archive version differs from Cargo.toml")
    args = [exe, "demo", "--json"]
    review = json.loads(subprocess.check_output(args, cwd=tmp))
    if (
        review["status"] != "review"
        or review["after"] != {"rows": 2, "columns": 1}
        or review["failure"] != "FAIL customer-merge"
        or review["control"] != "PASS"
        or set(review["files"]) != {"README.md", "check.py", "failing.csv", "control.csv"}
    ):
        raise SystemExit("Unexpected demo result")
    args.extend(["--out", "report", "--approve", review["review_id"]])
    saved = json.loads(subprocess.check_output(args, cwd=tmp))
    if (
        saved["status"] != "exported"
        or saved["review_id"] != review["review_id"]
        or saved["files"] != review["files"]
    ):
        raise SystemExit("Export differs from preview")
    report = Path(tmp, "report")
    if {path.name for path in report.iterdir()} != set(review["files"]):
        raise SystemExit("Unexpected files in export")
    for filename, content in review["files"].items():
        if (report / filename).read_bytes() != content.encode():
            raise SystemExit("Exported bytes differ from preview")
    for csv, expected in [("failing.csv", "FAIL customer-merge"), ("control.csv", "PASS")]:
        cmd = [sys.executable, "-I", "-B", "check.py", csv]
        if subprocess.check_output(cmd, cwd=report, text=True).splitlines() != [expected]:
            raise SystemExit(f"Unexpected verdict for {csv}")
    print(f"{reported} verified. Demo, export and both replays passed.")
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
(folder / (archive.name + ".sha256")).write_bytes(f"{digest}  {archive.name}\n".encode())
print(f"{archive.name}  {digest}")
