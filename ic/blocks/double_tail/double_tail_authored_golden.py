"""Pin the four complete authored constructions on both supported PDKs."""

from collections.abc import Iterator
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout import golden
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    files = runfiles.Create()
    assert files is not None
    for name in ("gf180mcuD", "sky130A"):
        located = files.Rlocation(
            f"_main/ic/blocks/double_tail/params/{name}.textproto"
        )
        assert located is not None
        p = parameters.parse(Path(located).read_text(), DoubleTailParams)
        pdk = pdks.load(name)
        for paired, feedback in (
            (False, "direct"),
            (True, "direct"),
            (True, "reversed"),
            (True, "balanced"),
        ):
            target = Layout(double_tail(p, pdk), pdk)
            result = draw_double_tail(
                p, target, paired_supply=paired, feedback=feedback
            )
            yield golden.drawn(
                f"{name} paired_supply={paired} feedback={feedback}",
                golden.cell_drawing(
                    target.finish(), result.native.fingers, target.describe()
                ),
            )


if __name__ == "__main__":
    golden.main(entries())
