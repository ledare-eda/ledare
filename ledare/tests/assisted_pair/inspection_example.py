# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Write the assisted pair's layout, as its build drew it (assisted_pair.stk),
and the inspection's reports of its nets ina and outa against their mates
across the pair's axis, x = 0, on m1, m2 and via1.

Usage: inspection_example.py <the rlocations of each process's
assisted_pair_<pdk>.gds and assisted_pair_<pdk>_lowered> -- --pdk=<pdk>
--out=<an absolute directory> [--radius-nm=<nm>]
"""

import argparse
import shutil
import sys
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.layout.routing.inspection import Frame, describe, inspect, open_lowered


def main() -> None:
    built, own = sys.argv[1:], []
    if "--" in built:
        at = built.index("--")
        built, own = built[:at], built[at + 1 :]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pdk", choices=("gf180mcuD", "sky130A"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--radius-nm", type=int, default=1000)
    args = parser.parse_args(own)
    if not args.out.is_absolute():
        parser.error("--out must be absolute")
    files = runfiles.Create()
    assert files is not None
    prefix = f"assisted_pair_{args.pdk}"
    block, drawn, rows = open_lowered([path for path in built if prefix + "_" in path])
    args.out.mkdir(parents=True, exist_ok=True)
    gds = next(path for path in built if path.endswith(prefix + ".gds"))
    shutil.copyfile(str(files.Rlocation(gds)), args.out / "layout.gds")
    # The pair's row mirrors about x = 0, its axis, which its diagram's
    # `mirror_x` states. Schematic intent does not choose this frame or
    # the layers and radius to inspect.
    for net in ("ina", "outa"):
        report = inspect(
            block,
            drawn,
            rows,
            net=net,
            frame=Frame("mirror_x", 0, 0),
            layers=("m1", "m2", "via1"),
            radius_nm=args.radius_nm,
        )
        (args.out / (net + ".txtpb")).write_text(text_format.MessageToString(report))
        print(describe(report))


if __name__ == "__main__":
    main()
