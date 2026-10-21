"""Write a complete assisted-row layout and pure geometric inspection reports."""

import argparse
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout import gds
from ic.ledare.layout.routing.assistance_case import build
from ic.ledare.layout.routing.inspection import Frame, describe, inspect
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pdk", choices=("gf180mcuD", "sky130A"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--radius-nm", type=int, default=1000)
    parser.add_argument(
        "--explicit",
        action="store_true",
        help="Use explicit terminal selection for comparison",
    )
    args = parser.parse_args()
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    pdk = pdks.load(args.pdk)
    case = build(pdk, assisted=not args.explicit)
    args.out.mkdir(parents=True, exist_ok=True)
    gds.write(case.cell, Tech(pdk), args.out / "layout.gds")
    # The specimen's row explicitly mirrors about x=0. Schematic intent does
    # not choose this frame or the layers/radius to inspect.
    for net in ("ina", "outa"):
        report = inspect(
            case.block,
            case.drawn,
            case.native,
            net=net,
            frame=Frame("mirror_x", 0, 0),
            layers=("m1", "m2", "via1"),
            radius_nm=args.radius_nm,
        )
        (args.out / (net + ".textproto")).write_text(
            text_format.MessageToString(report)
        )
        print(describe(report))


if __name__ == "__main__":
    main()
