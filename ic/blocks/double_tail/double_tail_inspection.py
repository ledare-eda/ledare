"""Inspect intent-selected route pairs in the authored comparator."""

import argparse
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import draw_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.ledare import parameters
from ic.ledare.layout import gds
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.inspection import Frame, describe, inspect
from ic.ledare.pdk import pdk as pdks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdk", choices=("gf180mcuD", "sky130A"))
    parser.add_argument(
        "kind",
        choices=("direct", "paired_supply", "reversed", "balanced"),
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--radius-nm", type=int, default=1000)
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/double_tail/params/{args.pdk}.textproto")
    assert path is not None
    p = parameters.parse(Path(path).read_text(), DoubleTailParams)
    pdk = pdks.load(args.pdk)
    target = Layout(double_tail(p, pdk), pdk)
    result = draw_double_tail(
        p,
        target,
        paired_supply=args.kind != "direct",
        feedback="balanced"
        if args.kind == "balanced"
        else "reversed"
        if args.kind == "reversed"
        else "direct",
    )
    # Native rows explicitly use the vertical axis x=0. Intent selects nets.
    frame = Frame("mirror_x", 0, 0)
    args.out.mkdir(parents=True, exist_ok=True)
    for net in ("inp", "fn", "outp"):
        report = inspect(
            target.schematic,
            result.drawn,
            result.native,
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
