"""Pin the complete authored mirror and its native placement on both PDKs."""

from collections.abc import Iterator

from ic.ledare.layout import golden
from ic.ledare.layout.routing import mirror_case
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    for name in ("gf180mcuD", "sky130A"):
        for layer in ("m2", "m3"):
            for dummies in (0, 1):
                case = mirror_case.build(pdks.load(name), layer=layer, dummies=dummies)
                yield golden.drawn(
                    f"{name} {layer} dummies={dummies}",
                    golden.cell_drawing(
                        case.cell, case.native.fingers, case.native.description
                    ),
                )


if __name__ == "__main__":
    golden.main(entries())
