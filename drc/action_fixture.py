# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Write a small GDS for the report action's integration test."""

from __future__ import annotations

import datetime
import sys

import gdstk


def main() -> None:
    library = gdstk.Library()
    cell = library.new_cell("metal")
    cell.add(gdstk.rectangle((0, 0), (0.1, 2), layer=68, datatype=20))
    library.write_gds(sys.argv[1], timestamp=datetime.datetime(2000, 1, 1))


if __name__ == "__main__":
    main()
