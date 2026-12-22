"""Assemble a candidate, then test the extracted CLI away from this checkout."""

import hashlib
import json
import os
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

target = os.environ["TARGET"]
version = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
windows = "windows" in target
name = "fake-repro.exe" if windows else "fake-repro"
binary = Path("target", target, "release", name)
files = [binary, Path("LICENSE"), Path("README.md"), Path("SECURITY.md")]
folder = Path("dist")
folder.mkdir(exist_ok=True)
base = f"fake-repro-{version}-{target}"
archive = folder / (base + (".zip" if windows else ".tar.gz"))
with tempfile.TemporaryDirectory() as tmp:
    if windows:
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
            for path in files:
                z.write(path, path.name)
        with zipfile.ZipFile(archive) as z:
            z.extractall(tmp)
    else:
        with tarfile.open(archive, "w:gz") as tar:
            for path in files:
                tar.add(path, arcname=path.name)
        with tarfile.open(archive) as tar:
            tar.extractall(tmp, filter="data")
    exe = Path(tmp, name)
    if exe.read_bytes() != binary.read_bytes():
        raise SystemExit("Archive verification failed")
    if target == "aarch64-pc-windows-msvc":
        print("Windows ARM64 cross-build. Native replay still required.")
    else:
        args = [exe, "demo", "--json"]
        review = json.loads(subprocess.check_output(args, cwd=tmp))
        if review["after"] != {"rows": 2, "columns": 1} or review["control"] != "PASS":
            raise SystemExit("Unexpected demo result")
        args.extend(["--out", "report", "--approve", review["review_id"]])
        saved = json.loads(subprocess.check_output(args, cwd=tmp))
        if saved["status"] != "exported" or saved["files"] != review["files"]:
            raise SystemExit("Export differs from preview")
        for filename, content in review["files"].items():
            if Path(tmp, "report", filename).read_bytes() != content.encode():
                raise SystemExit("Exported bytes differ from preview")
digest = hashlib.sha256(archive.read_bytes()).hexdigest()
(folder / (archive.name + ".sha256")).write_bytes(f"{digest}  {archive.name}\n".encode())
print(f"{archive.name}  {digest}")
