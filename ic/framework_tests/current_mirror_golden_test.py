"""Pin the current mirror's m3 variant (current_mirror_case.py), which the
block's own golden doesn't draw, and its native placement, on both PDKs."""

from collections.abc import Iterator

from ic.framework_tests import current_mirror_case
from ic.ledare.layout import golden
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    for name in current_mirror_case.PROCESSES:
        p = current_mirror_case.params(name)
        case = current_mirror_case.build(pdks.load(name), p, layer="m3")
        yield golden.drawn(
            f"{name} m3",
            golden.cell_drawing(
                case.cell, case.native.fingers, case.native.description
            ),
        )


if __name__ == "__main__":
    golden.main(entries())
