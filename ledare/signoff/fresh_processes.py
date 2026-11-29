# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a test's code prints in fresh processes, each with its own seed of
Python's hashes (`PYTHONHASHSEED`) and protobuf's own of its maps, which
each process draws, so that a test holds that an encoding of values read
of protobuf's maps is the same bytes in every process, as an action's key
holds them (signoff/pool_readings.py's `by_name`)."""

from __future__ import annotations

import os
import subprocess
import sys
from collections.abc import Sequence

# How many processes a test runs: protobuf's maps of the tests' sizes
# iterate in another order in most of them.
PROCESSES = 8


def printed(code: str, seeds: Sequence[int] = range(PROCESSES)) -> list[str]:
    """What `code`, Python's, prints in a fresh process for each of
    `seeds`, its `PYTHONHASHSEED`, importing what the test imports."""
    found = []
    for seed in seeds:
        run = subprocess.run(
            [sys.executable, "-c", code],
            env={
                **os.environ,
                "PYTHONHASHSEED": str(seed),
                "PYTHONPATH": os.pathsep.join(sys.path),
            },
            capture_output=True,
            text=True,
            check=False,
        )
        if run.returncode:
            raise AssertionError(f"the process of seed {seed} failed:\n{run.stderr}")
        found.append(run.stdout)
    return found
