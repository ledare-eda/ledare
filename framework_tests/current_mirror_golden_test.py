"""Pin the current mirror's m3 variant (current_mirror_case.py), its
diagram with the output collected on m3, which the block's own golden
doesn't draw, and its native placement, on both PDKs.

    current_mirror_golden_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> <golden test's arguments>
"""

import sys
from collections.abc import Iterator

from framework_tests import current_mirror_case
from ledare.layout import golden
from ledare.pdk import pdk as pdks


def entries(files: current_mirror_case.Files) -> Iterator[golden.Entry]:
    for name in current_mirror_case.PROCESSES:
        p = current_mirror_case.params(name)
        case = current_mirror_case.build(files, pdks.load(name), p, layer="m3")
        yield golden.drawn(
            f"{name} m3",
            golden.cell_drawing(
                case.cell, case.native.fingers, case.native.description
            ),
        )


if __name__ == "__main__":
    files, rest = current_mirror_case.Files.parse(sys.argv[1:])
    golden.main(entries(files), rest)
