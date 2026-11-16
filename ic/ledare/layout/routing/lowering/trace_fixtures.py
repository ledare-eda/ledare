"""Writes the traces of the lowering's requests that drawing the picture
fixtures makes (fixture_goldens), each fixture on each PDK, each lowered by
the Python library in this process (in_process.py), through the test-only
hook (tracing.py): for the comparison of the Python lowering with
the Rust that replaces it (proposals/lowering_in_rust.md, "Comparing").

    bazel run //ic/ledare/layout/routing/lowering:trace_fixtures -- \\
        --output=<dir> [--family=<family>]... [--fixture=<name>]... \\
        [--pdk=<pdk>]... [--text]

Each request's trace goes to ``<dir>/<family>/<fixture>.<pdk>/<n>.<entry>
.binpb``, its number its place among the fixture's requests, and with
``--text`` its textproto beside it; a fixture whose drawing fails says why
and writes the traces so far. It prints each fixture's requests and its
events by kind."""

from __future__ import annotations

import argparse
import re
import sys
from collections import Counter
from pathlib import Path

from google.protobuf import text_format

from ic.ledare.layout.routing.lowering import in_process, trace_pb2, tracing
from ic.ledare.layout.routing.pictures import fixture_goldens


def kinds(trace: trace_pb2.Trace) -> Counter[str]:
    """``trace``'s events by kind, a native call's by its entry too."""
    found: Counter[str] = Counter()
    for event in trace.events:
        kind = str(event.WhichOneof("kind"))
        found[f"native.{event.native.entry}" if kind == "native" else kind] += 1
    return found


def _directory(name: str) -> str:
    return re.sub(r"[^A-Za-z0-9_.+-]+", "_", name)


def write(traces: list[trace_pb2.Trace], directory: Path, text: bool) -> None:
    """``traces`` in ``directory``, one file each, numbered in order."""
    directory.mkdir(parents=True, exist_ok=True)
    width = len(str(len(traces)))
    for n, trace in enumerate(traces):
        # Named whole: `with_suffix` would take the entry for a suffix.
        stem = f"{n:0{width}d}.{trace.entry}"
        (directory / f"{stem}.binpb").write_bytes(trace.SerializeToString())
        if text:
            (directory / f"{stem}.txtpb").write_text(text_format.MessageToString(trace))


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--family", action="append", choices=fixture_goldens.FAMILIES)
    parser.add_argument("--fixture", action="append")
    parser.add_argument("--pdk", action="append", choices=fixture_goldens.PDKS)
    parser.add_argument("--text", action="store_true")
    args = parser.parse_args(argv)
    if args.output.exists():
        print(f"{args.output} exists; give a new directory", file=sys.stderr)
        return 2
    total: Counter[str] = Counter()
    failed = 0
    for family in args.family or fixture_goldens.FAMILIES:
        for fixture in fixture_goldens.fixtures(family):
            if args.fixture and fixture.name not in args.fixture:
                continue
            for pdk in args.pdk or fixture_goldens.PDKS:
                said = ""
                with in_process.python_lowering(), tracing.recording() as traces:
                    try:
                        fixture.drawn(pdk)
                    except Exception as error:
                        said = f" failed: {type(error).__name__}: {error}"
                        failed += 1
                name = f"{family}/{fixture.name} {pdk}"
                write(
                    traces,
                    args.output / family / _directory(f"{fixture.name}.{pdk}"),
                    args.text,
                )
                found: Counter[str] = Counter()
                for trace in traces:
                    found.update(kinds(trace))
                total.update(found)
                entries = Counter(t.entry for t in traces)
                print(
                    f"{name}: {len(traces)} requests {dict(sorted(entries.items()))}, "
                    f"events {dict(sorted(found.items()))}{said}"
                )
    print(f"events {dict(sorted(total.items()))}; {failed} fixtures failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
