"""Run HawkEye on the working tree or on lint's sandboxed source inputs."""

import argparse
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from tools.lint.spdx_runfiles import CONFIG_RUNFILES, HAWKEYE_RUNFILE


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, fromfile_prefix_chars="@")
    parser.add_argument("mode", choices=["check", "fix"])
    parser.add_argument("--report", type=Path)
    parser.add_argument("--source-root", type=Path)
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_intermixed_args(argv)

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

    if args.report is not None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for source in args.paths:
                relative = source.relative_to(args.source_root).with_suffix("")
                target = root / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.symlink_to(source.absolute())
            status = run_hawkeye(hawkeye, configs, "check", root, [])
        if status == 0:
            args.report.touch()
        return status

    root = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"])
    working_directory = Path(os.environ.get("BUILD_WORKING_DIRECTORY", root))
    paths = [working_directory / path for path in args.paths]
    mode = "format" if args.mode == "fix" else "check"
    return run_hawkeye(hawkeye, configs, mode, root, paths)


def run_hawkeye(
    hawkeye: Path, configs: Sequence[Path], mode: str, root: Path, paths: Sequence[Path]
) -> int:
    """Check or format both source trees against their respective policy."""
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
