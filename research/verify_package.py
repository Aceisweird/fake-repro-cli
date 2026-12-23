"""Check package contents and local documentation links before release."""

import posixpath
import re
import subprocess
import tarfile
import tomllib
from pathlib import Path
from urllib.parse import urlsplit


def check_links(name: str, text: str, available: set[str]) -> None:
    """Check inline Markdown links and images relative to the reader's copy."""
    for link in re.findall(r"\]\(([^)]+)\)", text):
        url = urlsplit(link)
        if url.scheme or url.netloc or not url.path:
            continue
        target = posixpath.normpath(posixpath.join(posixpath.dirname(name), url.path))
        if target not in available:
            raise SystemExit(f"Missing link target in {name}: {target}")


root = Path(__file__).resolve().parents[1]
manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]
prefix = f"{manifest['name']}-{manifest['version']}"
tracked = set(
    subprocess.check_output(["git", "ls-files", "-z"], cwd=root).decode("utf-8").split("\0")
)
sources = {p[1:] for p in manifest["include"] if "*" not in p}
sources.update(p for p in tracked if p.startswith("src/") and p.endswith(".rs"))
if not sources <= tracked:
    raise SystemExit("Package contains untracked sources")
for name in sorted(tracked):
    if name.endswith(".md"):
        check_links(name, (root / name).read_text(encoding="utf-8"), tracked)
check_links(
    "README.md",
    (root / "docs/binary.md").read_text(encoding="utf-8"),
    {"README.md", "LICENSE", "SECURITY.md"},
)
generated = {"Cargo.toml.orig", ".cargo_vcs_info.json"}
with tarfile.open(root / "target" / "package" / f"{prefix}.crate") as tar:
    expected = {f"{prefix}/{name}" for name in sources | generated}
    if len(tar.getmembers()) != len(expected) or set(tar.getnames()) != expected:
        raise SystemExit("Unexpected package contents")
    readme = manifest["readme"]
    text = tar.extractfile(f"{prefix}/{readme}").read().decode("utf-8")
    check_links(readme, text, sources)
    for item in tar:
        if not item.isfile():
            raise SystemExit("Package must contain regular files")
        name = item.name.removeprefix(prefix + "/")
        if name in {"Cargo.toml", ".cargo_vcs_info.json"}:
            continue
        source = root / ("Cargo.toml" if name == "Cargo.toml.orig" else name)
        if tar.extractfile(item).read() != source.read_bytes():
            raise SystemExit("Packaged source differs from checkout")
print(f"Verified {len(expected)} package files")
