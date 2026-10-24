"""Updates every golden file of what layout code draws, after a change that
is meant to draw something else: finds the tests under //ic tagged
"layout_golden" with `bazel query`, builds them all at once, and runs each
with `bazel run <test> -- --update`, which writes its golden file into the
source tree (see "Changing what layout code draws" in
ic/ledare/docs/layout.md). `bazel run` refuses a sharded test, and an
update needs every entry, so both commands run with
--test_sharding_strategy=disabled.

    bazel run //ic/ledare/layout:golden_update [-- <bazel options>]

The options, such as --local_resources=cpu=4, are passed to the `bazel
build` and `bazel run` commands it runs. It runs the `bazel` on the PATH,
or the one $BAZEL names (say, bazelisk).
"""

from __future__ import annotations

import os
import subprocess
import sys
from collections.abc import Sequence

_QUERY = 'attr(tags, "\\blayout_golden\\b", tests(//ic/...))'

# A sharded test runs as one, drawing every entry; given to the build too,
# so that the runs reuse its analysis.
_UNSHARDED = "--test_sharding_strategy=disabled"


def main(argv: Sequence[str]) -> int:
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("Run it with bazel run, which says where the source tree is.")
        return 2
    bazel = os.environ.get("BAZEL", "bazel")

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
        targets = run("query", _QUERY, capture=True).split()
        if not targets:
            print("No golden tests found.")
            return 1
        # Build them all at once, then update one after the other.
        run("build", _UNSHARDED, *argv, *targets)
        for target in targets:
            run("run", _UNSHARDED, *argv, target, "--", "--update")
    except subprocess.CalledProcessError as error:
        print(f"{' '.join(error.cmd)} failed")
        return error.returncode
    print(f"Updated the golden files of {len(targets)} tests:")
    for target in targets:
        print(f"  {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
