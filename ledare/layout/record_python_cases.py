"""Records what extraction.py and floating.py give of each input that their
tests and the parities' fixtures feed them, for the crate's tests to hold
the Rust to once step 11d-2b deletes the Python
(extraction/python_cases.proto, extraction/python_cases_tests.rs): it runs
those tests with each of the functions that the Rust ports wrapped, and
records the outermost call of each, its arguments and what it returned or
raised, by the test that made it; and flattens LabelsTest's cells, which
its tests read of `_flat`'s parts (`_labels`).

    bazel run //ledare/layout:record_python_cases -- \\
        $PWD/ledare/layout/extraction/testdata

writes python_cases.txtpb there, a case a line, and python_strips.binpb, the
strips' thousands of calls. Each GDS's dates and its path are fixed ones
(`_dated`, `DIRECTORY`), so that a recording of the same Python writes the
same bytes; python_cases_test replays every recorded case through the live
Python and holds its outputs to the recorded ones."""

from __future__ import annotations

import functools
import hashlib
import struct
import sys
import tempfile
import unittest
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import gdstk
from google.protobuf import text_format

from ledare.circuit import external_spice
from ledare.layout import (
    diffusion_parity_test,
    extraction,
    extraction_test,
    flat_parity_test,
    floating,
    floating_test,
    python_cases,
)

# The tests whose calls are recorded.
MODULES = (extraction_test, floating_test, diffusion_parity_test, flat_parity_test)

# The flat parity's fixture that isn't recorded, of megabytes of GDS, where
# Python recursed too deep and the Rust walks on (flat_tests.rs's
# `a_deep_hierarchy_is_walked_by_a_stack`).
UNRECORDED_FLATS = ("test_where_python_recursed_too_deep_the_walk_writes",)

# The flat parity's fixtures recorded without their GDS, of megabytes, which
# the crate's test builds again of the same records, by name: the 4,550
# placements of `_drift`, whose translations gdstk summed in floating point.
GENERATED_FLATS = {"test_translations_sum_as_gdstk_sums_them": "drift"}

# A fixed date for each GDS's BGNLIB and BGNSTR records, and a fixed
# directory for its path, so that a recording of the same Python writes the
# same bytes: none of them changes what the functions give.
DATE = (2000, 1, 1, 0, 0, 0) * 2
DIRECTORY = "/tmp/fixture"

HEADER = """\
# proto-file: ledare/layout/extraction/python_cases.proto
# proto-message: ledare.layout.extraction.PythonCases

# What extraction.py and floating.py gave of every input that their tests and
# the parities' fixtures fed them, a case a line, and python_strips.binpb the
# strips' 3,206 calls; the crate's python_cases_tests.rs holds the Rust to
# every case. Recorded from the Python of main edb42b9aa, the last that
# changed extraction.py (99f20ae85) and floating.py (c1832f693), by
# ledare/layout/record_python_cases.py, as its docstring says:
#
#     bazel run //ledare/layout:record_python_cases -- \\
#         $PWD/ledare/layout/extraction/testdata
#
# - Each test's calls of `_diffusions`, `_strips`, `_shapes`,
#   `floating.eliminate`, `_named_nets`, `_points`, `_plate_points`,
#   `_check_plates` and `_flat`, the outermost alone, of extraction_test,
#   floating_test, diffusion_parity_test and flat_parity_test; and
#   LabelsTest's cells flattened, with the nets' labels and without.
# - Left out: flat_parity_test's fixture where Python recursed too deep, of
#   megabytes, which flat_tests.rs's `a_deep_hierarchy_is_walked_by_a_stack`
#   holds. Its `_drift`, of megabytes too, is recorded without its GDS,
#   which python_cases_tests.rs builds again of the same records.
# - Each GDS's BGNLIB and BGNSTR dates are 2000-01-01, and its path is
#   under /tmp/fixture, so that a recording writes the same bytes.
# - python_cases_test replays every case through the live Python, until
#   step 11d-2b deletes it with the Python and the recorder.

"""


class _Recorder:
    """The calls that the tests make, as cases of `PythonCases`."""

    def __init__(self) -> None:
        self.cases = python_cases.message("PythonCases")
        self.test = ""
        self._depth = 0
        # Each recorded GDS's path, and its fixed one; the netlist that an
        # elimination is of.
        self.paths: dict[str, str] = {}
        self.given: Any = None
        # How each netlist was parsed, by its object's identity, and the
        # PDK of each vocabulary.
        self._netlists: dict[int, tuple[str, str, str, bool]] = {}
        self._vocabularies: dict[int, str] = {}
        self._kept: list[object] = []

    def normalized(self, words: str) -> str:
        """`words` with each recorded GDS's path its fixed one."""
        for given, fixed in self.paths.items():
            words = words.replace(given, fixed)
        return words

    def netlist(self, field: Any, spice: external_spice.Spice) -> None:
        module, text, pdk, generated = self._netlists[id(spice)]
        field.module, field.text, field.pdk, field.generated = (
            module,
            text,
            pdk,
            generated,
        )

    def wrap_parsing(self) -> Iterator[None]:
        parse, vocabulary = external_spice.parse, external_spice.vocabulary

        def parsed(
            module: str,
            text: str,
            words: external_spice.Vocabulary,
            generated: bool = False,
        ) -> external_spice.Spice:
            spice = parse(module, text, words, generated)
            self._kept.append(spice)
            self._netlists[id(spice)] = (
                module,
                text,
                self._vocabularies[id(words)],
                generated,
            )
            return spice

        def vocabulary_of(pdk: Any) -> external_spice.Vocabulary:
            words = vocabulary(pdk)
            self._kept.append(words)
            self._vocabularies[id(words)] = "" if pdk is None else pdk.name
            return words

        setattr(external_spice, "parse", parsed)
        setattr(external_spice, "vocabulary", vocabulary_of)
        yield
        setattr(external_spice, "parse", parse)
        setattr(external_spice, "vocabulary", vocabulary)

    def wrap(
        self,
        owner: object,
        name: str,
        record: Callable[..., Any],
        result: Callable[[Any, Any], None],
    ) -> Iterator[None]:
        """`owner.name` wrapped: each outermost call recorded by `record`,
        of its arguments, and its result by `result`, or what it raised."""
        original = getattr(owner, name)

        @functools.wraps(original)
        def wrapped(*arguments: Any, **keywords: Any) -> Any:
            method = self.test.rsplit(".", 1)[-1]
            skipped = name == "_flat" and method in UNRECORDED_FLATS
            if self._depth or skipped:
                return original(*arguments, **keywords)
            case = record(*arguments, **keywords)
            case.origin.test = self.test
            self._depth += 1
            try:
                given = original(*arguments, **keywords)
            except Exception as error:
                case.raised.class_name = type(error).__name__
                case.raised.words = self.normalized(str(error))
                raise
            finally:
                self._depth -= 1
            result(case, given)
            return given

        setattr(owner, name, wrapped)
        yield
        setattr(owner, name, original)


def _record(recorder: _Recorder) -> list[Iterator[None]]:
    """The wrappers of every recorded function."""
    cases = recorder.cases

    def diffusion(shapes: Any, points: Any) -> Any:
        case = cases.diffusions.add()
        for name, polygons in shapes.items():
            layer = case.layers.add(name=name)
            for polygon in polygons:
                shape = layer.polygons.add()
                shape.x.extend(float(x) for x, _ in polygon.points)
                shape.y.extend(float(y) for _, y in polygon.points)
        for name, x, y in points:
            case.transistors.add(name=name, x=x, y=y)
        return case

    def figures(case: Any, found: Any) -> None:
        for name, d in found.items():
            case.figures.add(
                name=name,
                nrd=d.nrd,
                nrs=d.nrs,
                sa_nm=d.sa_nm,
                sb_nm=d.sb_nm,
                estimated=d.estimated,
                beyond=d.beyond,
            )

    def strips(cuts: Any, b0: int, b1: int, depth: float) -> Any:
        case = cases.strips.add(b0=b0, b1=b1, depth=depth)
        case.depth_is_int = isinstance(depth, int)
        for d, s, e in cuts:
            case.cuts.add(distance=d, start=s, end=e)
        return case

    def squares(case: Any, total: float) -> None:
        case.squares = total

    def elimination(spice: Any, kept: Any = ()) -> Any:
        case = cases.eliminations.add()
        recorder.netlist(case.netlist, spice)
        case.kept.extend(sorted(kept))
        recorder.given = spice
        return case

    def eliminated(case: Any, found: Any) -> None:
        spice, taken = found
        case.eliminated, case.nodes, case.pairs = spice.text(), taken.nodes, taken.pairs
        case.unchanged = spice == recorder.given

    def named_nets(spice: Any, ext: str, named_ext: str) -> Any:
        case = cases.named_nets.add(ext=ext, named_ext=named_ext)
        recorder.netlist(case.netlist, spice)
        return case

    def named(case: Any, spice: Any) -> None:
        case.named = spice.text()

    def points(spice: Any, res_ext: str, um_per_unit: float) -> Any:
        case = cases.points.add(res_ext=res_ext, um_per_unit=um_per_unit)
        recorder.netlist(case.netlist, spice)
        return case

    def found_points(case: Any, found: Any) -> None:
        for name, x, y in found:
            case.points.add(name=name, x=x, y=y)

    def plate_points(
        spice: Any, ext: str, res_ext: str, um_per_unit: float, pdk: Any
    ) -> Any:
        case = cases.plate_points.add(
            ext=ext, res_ext=res_ext, um_per_unit=um_per_unit, pdk=pdk.name
        )
        recorder.netlist(case.netlist, spice)
        return case

    def plates(case: Any, found: Any) -> None:
        for name, (x, y) in found.items():
            case.plates.add(name=name, x=x, y=y)

    def check_plates(spice: Any, found: Any, turned: Any, pdk: Any) -> Any:
        case = cases.check_plates.add(pdk=pdk.name)
        recorder.netlist(case.netlist, spice)
        for name, (x, y) in found.items():
            case.plates.add(name=name, x=x, y=y)
        for x0, y0, x1, y1 in turned:
            case.turned.add(x0=x0, y0=y0, x1=x1, y1=y1)
        return case

    def flat(
        gds: Path,
        workdir: Path,
        nets: bool,
        pin_layers: Any = (),
        fill: Any = ({}, set()),
    ) -> Any:
        fixed = f"{DIRECTORY}/{Path(gds).name}"
        recorder.paths[str(gds)] = fixed
        case = cases.flats.add(gds_path=fixed, nets=nets)
        generated = GENERATED_FLATS.get(recorder.test.rsplit(".", 1)[-1])
        if generated is None:
            case.gds = _dated(Path(gds).read_bytes())
        else:
            case.generated = generated
        for layer, datatype in sorted(pin_layers):
            case.pin_layers.add(layer=layer, datatype=datatype)
        conductors, marks = fill
        for (fl, fd), (tl, td) in sorted(conductors.items()):
            move = case.fill_conductors.add()
            move.to.layer, move.to.datatype = tl, td
            getattr(move, "from").layer, getattr(move, "from").datatype = fl, fd
        for layer, datatype in sorted(marks):
            case.fill_marks.add(layer=layer, datatype=datatype)
        return case

    def flattened(case: Any, path: Path) -> None:
        written = Path(path).read_bytes()
        case.flat_sha256 = hashlib.sha256(written).hexdigest()
        case.flat_length = len(written)

    def shapes(gds: Path, layers: Any) -> Any:
        case = cases.shapes.add(gds=_dated(Path(gds).read_bytes()))
        for name, (layer, datatype) in layers.items():
            case.layers.add(name=name, layer=layer, datatype=datatype)
        return case

    def read(case: Any, found: Any) -> None:
        for name, polygons in found.items():
            layer = case.shapes.add(name=name)
            for polygon in polygons:
                shape = layer.polygons.add()
                shape.x.extend(float(x) for x, _ in polygon.points)
                shape.y.extend(float(y) for _, y in polygon.points)

    return [
        recorder.wrap_parsing(),
        recorder.wrap(extraction, "_diffusions", diffusion, figures),
        recorder.wrap(extraction, "_strips", strips, squares),
        recorder.wrap(floating, "eliminate", elimination, eliminated),
        recorder.wrap(extraction, "_named_nets", named_nets, named),
        recorder.wrap(extraction, "_points", points, found_points),
        recorder.wrap(extraction, "_plate_points", plate_points, plates),
        recorder.wrap(extraction, "_check_plates", check_plates, lambda case, _: None),
        recorder.wrap(extraction, "_flat", flat, flattened),
        recorder.wrap(extraction, "_shapes", shapes, read),
    ]


def _dated(gds: bytes) -> bytes:
    """`gds` with its BGNLIB and BGNSTR records of `DATE`, which neither
    the flattening nor the reading of shapes reads."""
    out, at = bytearray(gds), 0
    while at + 4 <= len(out):
        length, kind = struct.unpack(">HB", out[at : at + 3])
        if length < 4:
            break
        if kind in (0x01, 0x05) and length == 28:
            out[at + 4 : at + 28] = struct.pack(">12h", *DATE)
        at += length
    return bytes(out)


def _labels(recorder: _Recorder) -> None:
    """The flat copies, with the nets' labels and without, of extraction_
    test's LabelsTest's cells: its oblong pin, its label off the pin's
    centre, its nets inside blocks turned and not, which its tests read of
    `_pins`, `_pin_shapes` and `_labels_inside`, each a part of `_flat`."""
    fixture = extraction_test.LabelsTest("test_pins_are_labels_not_marked_as_nets")
    fixture.setUp()
    library = gdstk.Library()
    library.add(fixture.top, fixture.child)
    with tempfile.TemporaryDirectory() as directory:
        gds = Path(directory) / "labels.gds"
        library.write_gds(str(gds))
        recorder.test = "ledare.layout.extraction_test.LabelsTest.setUp"
        for nets in (True, False):
            extraction._flat(
                gds, Path(directory) / f"flat_{nets}", nets, pin_layers={(34, 10)}
            )


def _tests(
    suite: unittest.TestSuite | unittest.TestCase,
) -> Iterator[unittest.TestCase]:
    """The tests of `suite`, each alone."""
    if isinstance(suite, unittest.TestCase):
        yield suite
        return
    for each in suite:
        yield from _tests(each)


def recorded() -> Any:
    """Every case that the tests feed the recorded functions, by test."""
    recorder = _Recorder()
    wrappers = _record(recorder)
    for wrapper in wrappers:
        next(wrapper)
    try:
        loader = unittest.TestLoader()
        failed = []
        for module in MODULES:
            for test in _tests(loader.loadTestsFromModule(module)):
                recorder.test = test.id()
                result = unittest.TestResult()
                test.run(result)
                for t, trace in result.failures + result.errors:
                    failed.append(t.id())
                    print(f"{t.id()}:\n{trace}", file=sys.stderr)
        if failed:
            raise RuntimeError(f"the recorded tests failed: {failed}")
        _labels(recorder)
    finally:
        for wrapper in reversed(wrappers):
            next(wrapper, None)
    return recorder.cases


def main(argv: list[str]) -> int:
    (directory,) = argv
    cases = recorded()
    # The strips, thousands of calls of a few numbers each, in binary; the
    # rest a case a line, as the golden files write an entry.
    strips = python_cases.message("PythonCases")
    strips.strips.extend(cases.strips)
    cases.ClearField("strips")
    lines = [
        f"{field.name} {{ "
        + text_format.MessageToString(
            case, as_one_line=True, use_short_repeated_primitives=True
        )
        + " }"
        for field in cases.DESCRIPTOR.fields
        for case in getattr(cases, field.name)
    ]
    out = Path(directory)
    (out / "python_cases.txtpb").write_text(HEADER + "\n".join(lines) + "\n")
    (out / "python_strips.binpb").write_bytes(
        strips.SerializeToString(deterministic=True)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
