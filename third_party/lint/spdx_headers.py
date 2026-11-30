# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run HawkEye on the working tree."""

import argparse
import os
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from third_party.lint.spdx_runfiles import CONFIG_RUNFILES, HAWKEYE_RUNFILE


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["check", "fix"])
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_args(argv)

    r = runfiles.Create()
    if r is None:
        parser.error("HawkEye requires Bazel runfiles")
    executable = r.Rlocation(HAWKEYE_RUNFILE)
    if executable is None:
        parser.error("cannot locate HawkEye in Bazel runfiles")
    hawkeye = Path(executable).absolute()
    configs = []
    for runfile in CONFIG_RUNFILES:
        config = r.Rlocation(runfile)
        if config is None:
            parser.error(f"cannot locate {runfile} in Bazel runfiles")
        configs.append(Path(config).absolute())

    root = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"])
    working_directory = Path(os.environ.get("BUILD_WORKING_DIRECTORY", root))
    paths = [working_directory / path for path in args.paths]
    mode = "format" if args.mode == "fix" else "check"
    return run_hawkeye(hawkeye, configs, mode, root, paths)


def run_hawkeye(
    hawkeye: Path, configs: Sequence[Path], mode: str, root: Path, paths: Sequence[Path]
) -> int:
    """Check or format the configured source trees against their policies."""
    return max(
        abs(
            subprocess.run(
                [hawkeye, "--config", config, mode, "--", *paths],
                cwd=root,
                check=False,
            ).returncode
        )
        for config in configs
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
