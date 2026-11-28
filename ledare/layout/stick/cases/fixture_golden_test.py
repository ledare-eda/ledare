"""Golden runner for one family of Ledare's cases on Stick, each case's
finished drawing on each of its PDKs (fixture_goldens.py)."""

import sys

from ledare.layout.golden import golden
from ledare.layout.stick.cases import fixture_goldens


def main() -> None:
    rest = fixture_goldens.configured(sys.argv[1:])
    parser = golden.parser()
    parser.add_argument("--family", choices=fixture_goldens.FAMILIES, required=True)
    args = parser.parse_args(rest)
    shard = golden.Shard.from_env()
    made = fixture_goldens.entries(args.family, shard=shard)
    sys.exit(golden.run(args, made, shard=shard))


if __name__ == "__main__":
    main()
