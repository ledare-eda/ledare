# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pin the current mirror's m3 variant (current_mirror_case.py), its
diagram with the output collected on m3, which the block's own golden
doesn't draw, and its native placement, on both PDKs: each entry the Drawing
that the drawing program wrote of it, handed to golden/block_golden.rs,
which compares them with the golden file or writes it with `--update`
(block_golden.py's `handed_over`).

    current_mirror_golden_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> <golden test's arguments>
"""

import sys
from collections.abc import Iterator

from framework_tests.private import current_mirror_case
from ledare.layout import block_golden
from ledare.pdk import testing as pdk_testing


def entries(files: current_mirror_case.Files) -> Iterator[block_golden.Entry]:
    for name in current_mirror_case.PROCESSES:
        p = current_mirror_case.params(name)
        case = current_mirror_case.build(files, pdk_testing.load(name), p, layer="m3")
        yield block_golden.drawn(f"{name} m3", case.drawing)


if __name__ == "__main__":
    files, rest = current_mirror_case.Files.parse(sys.argv[1:])
    args = block_golden.parser().parse_args(rest)
    sys.exit(block_golden.handed_over(args, entries(files), []))
