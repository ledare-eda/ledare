"""Pin all three opt-in OTA constructions on both PDKs."""

from collections.abc import Iterator
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_routing_layout import Output, draw_ota
from ic.ledare import parameters
from ic.ledare.layout import golden
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    files = runfiles.Create()
    assert files is not None
    variants: tuple[Output, ...] = ("trunk", "branch", "m4")
    for name in ("gf180mcuD", "sky130A"):
        pdk = pdks.load(name)
        path = files.Rlocation(f"_main/ic/blocks/ota/params/{name}.textproto")
        assert path is not None
        p = parameters.parse(Path(path).read_text(), OtaParams)
        for variant in variants:
            target = Layout(ota(p, pdk), pdk)
            result = draw_ota(p, target, output=variant)
            yield golden.drawn(
                f"{name} {variant}",
                golden.cell_drawing(
                    target.finish(), result.native.fingers, result.native.description
                ),
            )


if __name__ == "__main__":
    golden.main(entries())
