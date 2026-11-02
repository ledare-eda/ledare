"""Golden runner for one family of Ledare's routing picture fixtures."""

import sys

from ic.ledare.layout import golden
from ic.ledare.layout.routing.pictures.fixture_goldens import FAMILIES, entries


def main() -> None:
    parser = golden.parser()
    parser.add_argument("--family", choices=FAMILIES, required=True)
    args = parser.parse_args()
    shard = golden.Shard.from_env()
    sys.exit(golden.run(args, entries(args.family, shard=shard), shard=shard))


if __name__ == "__main__":
    main()
