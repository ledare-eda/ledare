"""Records the Python lowering requests of the two moved Stick `PathsTest` cases
(`widths`/`square_small` on `gf180mcuD`, baseline and stated paired-array),
including the four direct `ProgramChecks.program` requests that
`//framework_tests:lowering_requests_record` skips because `ProgramChecks`
invokes `:lower` directly instead of `lowered.result_of`:

    bazel run //framework_tests:stick_paths_requests_record -- --output=<dir>

Writes the two complete 4-request `CorpusEntry` files (2 baseline
`lowered.result_of` requests + 2 direct `ProgramChecks.program` requests each)
under `<dir>/tests/`, composing with an existing recording directory written by
`//framework_tests:lowering_requests_record` at the base commit. Step 17
deletes it with `lowering_requests_record`."""

from __future__ import annotations

import argparse
import dataclasses
import os
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any
from unittest import mock

from ledare.layout.layout import order
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.routing.lowering import (
    lowering_corpus_pb2,
    lowering_pb2,
    messages,
    recording,
    request_checks,
)
from ledare.layout.routing.lowering.request_checks import Lowering
from ledare.layout.statements import Ordered
from ledare.layout.stick.cases import case_drawing, fixture_goldens

_PREFIX = "ledare.layout.stick.cases.requests_test.PathsTest"


def _case(family: str, name: str, pdk: str) -> Lowering:
    calls: list[Lowering] = []
    orig = lowered.lower

    def capture(
        snapshot: Any, graph: Any, pins: Any, objects: Any = None, **kwargs: Any
    ) -> DrawnGraph:
        calls.append(Lowering(snapshot, graph, pins, objects))
        return orig(snapshot, graph, pins, objects, **kwargs)

    with mock.patch.object(lowered, "lower", capture):
        case_drawing.drawn(family, name, pdk)
    (call,) = calls
    return call


def _record_one(run: Any) -> list[lowering_pb2.LoweringRequest]:
    orig_program = request_checks.ProgramChecks.program
    with recording.recording() as kept:

        def wrapped_program(
            self: request_checks.ProgramChecks, entry: str, request: Any
        ) -> Any:
            message = lowering_pb2.LoweringRequest()
            getattr(message, entry).CopyFrom(messages.message_of(request))
            kept.append(message)
            return orig_program(self, entry, request)

        with mock.patch.object(
            request_checks.ProgramChecks, "program", wrapped_program
        ):
            run(request_checks.ProgramChecks())
    return list(kept)


def _four_small_arrays(checks: request_checks.ProgramChecks) -> None:
    checks.decided(_case("widths", "square_small", "gf180mcuD"))


def _stated_paired_array(checks: request_checks.ProgramChecks) -> None:
    given = _case("widths", "square_small", "gf180mcuD")
    pair = ("vss_pin@taps", "vss_col@taps")
    given = dataclasses.replace(
        given,
        graph=dataclasses.replace(
            given.graph,
            orders=tuple(o for o in given.graph.orders if set(o.items) != set(pair)),
        ),
        snapshot=dataclasses.replace(
            given.snapshot,
            stated=(
                *(
                    s
                    for s in given.snapshot.stated
                    if not isinstance(s, Ordered) or {s.first, s.second} != set(pair)
                ),
                order(pair[0], pair[1], "left of", layers=("via2", "m2", "m3")),
            ),
        ),
    )
    checks.decided(given)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", required=True, help="the entries' directory")
    parser.add_argument(
        "--diagrams",
        nargs="+",
        default=[],
        help="the cases' diagrams, by their rlocation paths",
    )
    args, stick = parser.parse_known_args(argv)
    fixture_goldens.configured([*(f"--diagram={d}" for d in args.diagrams), *stick])

    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    tests_dir = here / args.output / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)

    for method, fn in (
        (
            "test_four_small_arrays_report_the_selection_that_parts_them",
            _four_small_arrays,
        ),
        (
            "test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap",
            _stated_paired_array,
        ),
    ):
        test_id = f"{_PREFIX}.{method}"
        reqs = _record_one(fn)
        entry = lowering_corpus_pb2.CorpusEntry(
            name=test_id, requests=reqs
        ).SerializeToString()
        (tests_dir / f"{test_id}.binpb").write_bytes(entry)
        print(f"{test_id}: {len(reqs)} requests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
