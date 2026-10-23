"""Pin the bank drawn from its picture on both PDKs, which the block's own
golden, of its authored layout, doesn't cover."""

from collections.abc import Iterator
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.blocks.mirror_bank.mirror_bank_picture import draw_bank_picture
from ic.ledare import parameters
from ic.ledare.layout import golden
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk import pdk as pdks


def entries() -> Iterator[golden.Entry]:
    files = runfiles.Create()
    assert files is not None
    for name in ("gf180mcuD", "sky130A"):
        pdk = pdks.load(name)
        path = files.Rlocation(f"_main/ic/blocks/mirror_bank/params/{name}.textproto")
        assert path is not None
        p = parameters.parse(Path(path).read_text(), MirrorBankParams)
        target = Layout(mirror_bank(p, pdk), pdk)
        draw_bank_picture(p, target)
        native = target.native_rows
        assert native is not None
        yield golden.drawn(
            name,
            golden.cell_drawing(target.finish(), native.fingers, native.description),
        )


if __name__ == "__main__":
    golden.main(entries())
