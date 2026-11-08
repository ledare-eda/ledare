"""Compile a textproto deterministically, reporting its source file and line."""

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--message", required=True, help="Python module.Message")
    parser.add_argument("--source", required=True, help="source path for diagnostics")
    parser.add_argument("textproto", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args(argv)
    module, _, name = args.message.rpartition(".")
    message: Message = getattr(importlib.import_module(module), name)()
    try:
        text_format.Parse(args.textproto.read_text(), message)
    except text_format.ParseError as error:
        line, column = error.GetLine(), error.GetColumn()
        reason = str(error)
        where = args.source
        if line is not None:
            where += f":{line}:{column}"
            reason = reason.split(" : ", 1)[-1]
        print(f"{where}: {reason}", file=sys.stderr)
        return 1
    args.out.write_bytes(message.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
