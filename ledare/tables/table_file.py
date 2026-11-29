# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where a table's writer puts its table: printed, or written to a path.

A writer, as a block's sign-off table's (`name_signoff_table`), prints its
table, or writes it to the path that its `--output` gives, which it takes
from the directory that `bazel run` started in, and never into the source
tree, where no table is (ledare/tables/tables.bzl).
"""

from __future__ import annotations

import os
import sys
from pathlib import Path


def write(text: str, output: str) -> None:
    """Prints `text`, or with `output`, writes it there, making its
    directory, `output` taken from `bazel run`'s working directory."""
    if not output:
        sys.stdout.write(text)
        return
    path = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."), output)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
