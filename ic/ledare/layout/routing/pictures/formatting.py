"""Keep the pictures in a block's Python files in their kept form: the
file I/O behind `bazel run //:format`, kept apart from the pictures package
that block code imports.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable

from ic.ledare.layout.routing.pictures.picture import PictureError
from ic.ledare.layout.routing.pictures.sources import pictures, rewritten


def format_files(
    paths: Iterable[str], *, check: bool, report: Callable[[str], None] = print
) -> int:
    """Rewrite each file's pictures in their kept form, or, with ``check``,
    report the files whose pictures aren't. Returns a process exit status."""
    status = 0
    for path in paths:
        with open(path, encoding="utf-8") as file:
            source = file.read()
        try:
            found = pictures(source)
            stale = {p.name: p.formatted() for p in found if not p.kept}
        except SyntaxError as error:
            report(f"{path}: {error}")
            status = 1
            continue
        except PictureError as error:
            report(f"{path}: {error}")
            status = 1
            continue
        if not stale:
            continue
        if check:
            for name in stale:
                report(
                    f"{path}: {name} isn't in its kept form; run bazel run //:format"
                )
            status = 1
            continue
        with open(path, "w", encoding="utf-8") as file:
            file.write(rewritten(source, stale))
    return status
