"""Pin the pre-extraction physical specimens with Ledare's golden workflow."""

from collections.abc import Iterator

from ic.ledare.layout import golden
from ic.ledare.layout.routing import segment_cases
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    for name in ("gf180mcuD", "sky130A"):
        for kind in ("bend", "transition", "branch", "dogleg"):
            case = segment_cases.build(pdks.load(name), kind)
            yield golden.drawn(f"{name} {kind}", golden.cell_drawing(case.cell, {}, ""))


if __name__ == "__main__":
    golden.main(entries())
