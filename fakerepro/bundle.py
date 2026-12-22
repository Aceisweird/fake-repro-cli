from __future__ import annotations

import hashlib
import json
from collections.abc import Mapping
from pathlib import Path

from .errors import Blocked
from .privacy import Change
from .recipe import DEVICE, TOKEN, Recipe, filenames, local_path
from .table import Dataset


def assemble(
    recipe: Recipe, failing: Dataset, control: Dataset, change: Change
) -> dict[str, bytes]:
    files: dict[str, bytes] = {}
    commands = []
    for prefix, data in (("failing", failing), ("control", control)):
        names = filenames(prefix, len(data))
        files.update((name, table.encode()) for name, table in zip(names, data, strict=True))
        commands.append(" ".join(recipe.command(names, local=False)))
    files[recipe.script_name] = recipe.script
    position = "header" if change.row < 0 else f"row {change.row + 1}"
    old, new = (json.dumps(v) for v in (change.old, change.new))
    requires = recipe.requires or (
        "Python 3.11+" if recipe.runtime.startswith("python") else recipe.runtime
    )
    files["README.md"] = f"""# Reproduction · {recipe.failure}

**Expected**

    {recipe.expected}

**Observed**

    {recipe.actual}

## Replay

Review the script before running it. Use this folder and the following environment.

    {requires}

```sh
{commands[0]}
{commands[1]}
```

Both commands should exit 0. The first prints `{recipe.marker}` and the second prints `PASS`.

The control changes file {change.file + 1}, {position}, column {change.column + 1} (JSON strings).

    {old} -> {new}

Matching results establish the symptom. Privacy and root cause require separate review.
""".encode()
    return files


def fingerprint(files: Mapping[str, bytes]) -> str:
    digest = hashlib.sha256()
    for name, payload in sorted(files.items()):
        digest.update(name.encode() + b"\0" + len(payload).to_bytes(8, "big") + payload)
    return digest.hexdigest()


def write_new(path: Path, files: Mapping[str, bytes]) -> None:
    try:
        if (
            not local_path(path)
            or path.parent.is_symlink()
            or any(not TOKEN.fullmatch(name) or DEVICE.match(name) for name in files)
        ):
            raise OSError
        path.mkdir(mode=0o700)
    except OSError:
        raise Blocked(
            "destination",
            "Could not create a new output folder.",
            "Choose an unused name under an existing writable folder.",
            4,
        ) from None
    created = []
    try:
        for name, data in files.items():
            target = path / name
            with target.open("xb") as stream:
                created.append(target)
                stream.write(data)
        if set(files) != {child.name for child in path.iterdir()} or any(
            not local_path(path / name) or (path / name).read_bytes() != data
            for name, data in files.items()
        ):
            raise OSError
    except BaseException as exc:
        try:
            for target in created:
                target.unlink(missing_ok=True)
            path.rmdir()
        except OSError:
            raise Blocked(
                "cleanup",
                "Writing failed and the output folder may be incomplete.",
                "Inspect the destination before using it.",
                4,
            ) from None
        if isinstance(exc, OSError):
            raise Blocked(
                "write", "Could not write the files.", "Check disk space and permissions.", 4
            ) from None
        raise
