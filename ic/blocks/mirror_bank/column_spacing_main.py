"""Entry point for the retained column-spacing comparison."""

from __future__ import annotations

import sys

from ic.blocks.mirror_bank.column_spacing import main

if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
