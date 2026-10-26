"""Updates the golden files of what layout code draws, after a change that
is meant to draw something else: finds the tests under //ic, or under the
patterns it is given, tagged "layout_golden" with `bazel query`, builds
them all at once, and runs each
with `bazel run <test> -- --update`, which writes its golden file into the
source tree (see "Changing what layout code draws" in
ic/ledare/docs/layout.md). `bazel run` refuses a sharded test, and an
update needs every entry, so both commands run with
--test_sharding_strategy=disabled.

    bazel run //ic/ledare/layout:golden_update [-- <patterns> <bazel options>]

Target patterns, such as //ic/blocks/strongarm/..., update the golden
tests under them only, and a pattern after `-`, such as
-//ic/blocks/strongarm/..., takes away those under it, in order, as Bazel
reads patterns; one that starts with `-` first takes them away from
//ic/.... The options, such as --local_resources=cpu=4, are passed to the
`bazel build` and `bazel run` commands it runs. Any other argument that
starts with `-` is an option, so an option gives its value after `=`.
It runs the `bazel` on the PATH, or the one $BAZEL names (say, bazelisk).
"""

from __future__ import annotations

import os
import subprocess
import sys
from collections.abc import Sequence

# The golden tests under the patterns, or under //ic by default.
_QUERY = 'attr(tags, "\\blayout_golden\\b", tests({}))'
_PATTERNS = ["//ic/..."]


def _expression(patterns: Sequence[str]) -> str:
    """The query expression of ``patterns`` in order, a pattern after `-`
    taking away what those before it give."""
    if not patterns or patterns[0].startswith("-"):
        patterns = [*_PATTERNS, *patterns]
    return patterns[0] + "".join(
        f" - {p[1:]}" if p.startswith("-") else f" + {p}" for p in patterns[1:]
    )


# A sharded test runs as one, drawing every entry; given to the build too,
# so that the runs reuse its analysis.
_UNSHARDED = "--test_sharding_strategy=disabled"


def main(argv: Sequence[str]) -> int:
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("Run it with bazel run, which says where the source tree is.")
        return 2
    bazel = os.environ.get("BAZEL", "bazel")
    patterns = [a for a in argv if a.startswith("-//") or not a.startswith("-")]
    options = [a for a in argv if a.startswith("-") and not a.startswith("-//")]

    def run(*command: str, capture: bool = False) -> str:
        done = subprocess.run(
            [bazel, *command],
            cwd=workspace,
            check=True,
            stdout=subprocess.PIPE if capture else None,
            text=True,
        )
        return done.stdout or ""

    try:
        expression = _expression(patterns)
        targets = run("query", _QUERY.format(expression), capture=True).split()
        if not targets:
            print(f"No golden tests found under {expression}.")
            return 1
        # Build them all at once, then update one after the other.
        run("build", _UNSHARDED, *options, *targets)
        for target in targets:
            run("run", _UNSHARDED, *options, target, "--", "--update")
    except subprocess.CalledProcessError as error:
        print(f"{' '.join(error.cmd)} failed")
        return error.returncode
    print(f"Updated the golden files of {len(targets)} tests:")
    for target in targets:
        print(f"  {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
