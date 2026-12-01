# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Print Ledare's user-facing agent instructions with resolved filesystem paths."""

import os
import re
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from docs import public_docs_runfiles

_LINK_RE = re.compile(r"(\[[^\]]*\]\()([^)\s]+)(\))")


def _resolve_docs() -> dict[str, Path]:
    """Return {basename: resolved_path} for every exported public doc."""
    locator = runfiles.Create()
    if locator is None:
        raise RuntimeError("Bazel runfiles are not available")
    resolved: dict[str, Path] = {}
    for rloc in public_docs_runfiles.PUBLIC_DOC_RUNFILES:
        located = locator.Rlocation(rloc)
        if located is None:
            raise FileNotFoundError(f"Could not locate runfile {rloc!r}")
        path = Path(os.path.realpath(located))
        resolved[path.name] = path
    return resolved


def render(docs: dict[str, Path]) -> str:
    """Render docs/agents.md with resolved paths and a full documentation map."""
    agents_path = docs["agents.md"]
    text = agents_path.read_text(encoding="utf-8")
    # Strip leading SPDX HTML comment for cleaner agent output.
    text = re.sub(r"\A<!--.*?-->\s*", "", text, flags=re.DOTALL)

    def rewrite_link(match: re.Match[str]) -> str:
        prefix, dest, suffix = match.groups()
        if "://" in dest or dest.startswith("#"):
            return match.group(0)
        target, sep, fragment = dest.partition("#")
        if target in docs:
            resolved = docs[target].as_posix()
            return f"{prefix}{resolved}{sep}{fragment}{suffix}"
        return match.group(0)

    rendered = _LINK_RE.sub(rewrite_link, text).rstrip()
    lines = [
        rendered,
        "",
        "## Public documentation files",
        "",
        "Resolved paths for the active Ledare version:",
        "",
    ]
    for name in sorted(docs):
        lines.append(f"- `{name}`: `{docs[name].as_posix()}`")
    return "\n".join(lines) + "\n"


def main(argv: Sequence[str] | None = None) -> int:
    _ = argv
    sys.stdout.write(render(_resolve_docs()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
