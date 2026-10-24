"""Inspect intent-selected route pairs of the double tail: the inputs', the
integrating nodes' and the outputs' routes, each against its mirror image,
as the pictures or the authored construction draw them."""

import argparse
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_authored
from ic.blocks.double_tail.double_tail_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ic.ledare import parameters
from ic.ledare.layout import gds
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.inspection import Frame, describe, inspect
from ic.ledare.pdk import pdk as pdks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdk", choices=("gf180mcuD", "sky130A"))
    parser.add_argument(
        "--layout",
        choices=("picture", "authored"),
        default="picture",
        help="the block's layout, drawn from its pictures, or the authored one",
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--radius-nm", type=int, default=1000)
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        f"_main/ic/blocks/double_tail/parameters/{args.pdk}.textproto"
    )
    assert path is not None
    p = parameters.parse(Path(path).read_text(), DoubleTailParameters)
    pdk = pdks.load(args.pdk)
    target = Layout(double_tail(p, pdk), pdk)
    if args.layout == "picture":
        drawn = draw_double_tail(p, target).lowered
        native = target.native_rows
        assert native is not None
    else:
        authored = draw_authored(p, target)
        drawn, native = authored.drawn, authored.native
    # Native rows explicitly use the vertical axis x=0. Intent selects nets.
    frame = Frame("mirror_x", 0, 0)
    args.out.mkdir(parents=True, exist_ok=True)
    for net in ("inp", "fn", "outp"):
        report = inspect(
            target.schematic,
            drawn,
            native,
            net=net,
            frame=frame,
            layers=("m1", "m2", "m3", "m4", "via1", "via2", "via3"),
            radius_nm=args.radius_nm,
        )
        (args.out / (net + ".textproto")).write_text(
            text_format.MessageToString(report)
        )
        print(describe(report), flush=True)
    gds.write(target.finish(), target.tech, args.out / "layout.gds")


if __name__ == "__main__":
    main()
