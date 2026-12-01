# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The files that a formatter of one suffix formats: those that it is given,
or every file that Git tracks or would track, without those that
rules_lint's Git attributes exclude."""

import os
import subprocess
from collections.abc import Sequence
from pathlib import Path


def project_files(paths: Sequence[str], suffix: str = "") -> list[Path]:
    """The files of ``suffix`` (".txtpb") among ``paths`` and under the
    directories among them, or in the repository if there are none."""
    if paths:
        candidates = [
            file
            for name in paths
            for file in (
                Path(name).rglob("*" + suffix) if Path(name).is_dir() else [Path(name)]
            )
        ]
    else:
        result = subprocess.run(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            check=True,
            stdout=subprocess.PIPE,
        )
        candidates = [
            Path(os.fsdecode(name)) for name in result.stdout.split(b"\0") if name
        ]
    files = sorted(
        {
            file
            for file in candidates
            if (not suffix or file.suffix == suffix) and file.is_file()
        }
    )
    if not files:
        return []
    # Match rules_lint's exclusions, including for explicit file arguments.
    attributes = subprocess.run(
        [
            "git",
            "check-attr",
            "-z",
            "--stdin",
            "rules-lint-ignored",
            "linguist-generated",
            "gitlab-generated",
        ],
        input=b"".join(os.fsencode(file) + b"\0" for file in files),
        stdout=subprocess.PIPE,
        check=True,
    ).stdout.split(b"\0")
    ignored = {
        Path(os.fsdecode(attributes[index]))
        for index in range(0, len(attributes) - 1, 3)
        if attributes[index + 2] in (b"set", b"true")
    }
    return [file for file in files if file not in ignored]


def files(paths: Sequence[str], suffix: str) -> list[Path]:
    """Select one suffix with the same discovery and exclusions as the CLI."""
    return project_files(paths, suffix)
