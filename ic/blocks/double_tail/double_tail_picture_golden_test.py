"""Pin both double tails drawn from their pictures on both PDKs, which the
block's own golden, of its authored layout, doesn't cover."""

from collections.abc import Iterator
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.blocks.double_tail.double_tail_picture import (
    Feedback,
    draw_double_tail_picture,
)
from ic.ledare import parameters
from ic.ledare.layout import golden
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    files = runfiles.Create()
    assert files is not None
    feedbacks: tuple[Feedback, ...] = ("balanced", "direct")
    for name in ("gf180mcuD", "sky130A"):
        pdk = pdks.load(name)
        path = files.Rlocation(f"_main/ic/blocks/double_tail/params/{name}.textproto")
        assert path is not None
        p = parameters.parse(Path(path).read_text(), DoubleTailParams)
        for feedback in feedbacks:
            target = Layout(double_tail(p, pdk), pdk)
            draw_double_tail_picture(p, target, feedback=feedback)
            native = target.native_rows
            assert native is not None
            yield golden.drawn(
                f"{name} {feedback}",
                golden.cell_drawing(
                    target.finish(), native.fingers, native.description
                ),
            )


if __name__ == "__main__":
    golden.main(entries())
