# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Compare the Bazel version pins byte for byte."""

import sys
from pathlib import Path


def main(version: Path, template_version: Path, report: Path) -> None:
    if version.read_bytes() != template_version.read_bytes():
        sys.exit(
            f"{template_version} must match {version}. "
            f"Copy {version} to {template_version}."
        )
    report.touch()


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]))
