"""The recorded cases of extraction/testdata/python_cases.txtpb held to the
live Python: every case replayed through the function that it records
(record_python_cases.py), its result, or what it raised, the one recorded,
every float to its bits. With the crate's python_cases_tests.rs, which
holds the Rust to the same cases, Python and Rust agree on every one, until
step 11d-2b deletes the Python and this test."""

from __future__ import annotations

import hashlib
import tempfile
import unittest
from pathlib import Path
from typing import Any

import gdstk
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import external_spice
from ledare.layout import extraction, flat_parity_test, floating, python_cases
from ledare.pdk import pdk as pdk_lib

RECORDED = "_main/ledare/layout/extraction/testdata/python_cases.txtpb"
STRIPS = "_main/ledare/layout/extraction/testdata/python_strips.binpb"


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _recorded() -> Any:
    cases = python_cases.message("PythonCases")
    text_format.Parse(_runfile(RECORDED).read_text(), cases)
    cases.MergeFromString(_runfile(STRIPS).read_bytes())
    return cases


def _parsed(netlist: Any) -> external_spice.Spice:
    pdk = pdk_lib.load(netlist.pdk).descriptor if netlist.pdk else None
    return external_spice.parse(
        netlist.module, netlist.text, external_spice.vocabulary(pdk), netlist.generated
    )


def _raised(call: Any) -> tuple[Any, tuple[str, str] | None]:
    """What `call` returned, and what it raised, by class and words."""
    try:
        return call(), None
    except Exception as error:
        return None, (type(error).__name__, str(error))


def _expected(case: Any) -> tuple[str, str] | None:
    return (
        (case.raised.class_name, case.raised.words) if case.raised.class_name else None
    )


class ReplayTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.cases = _recorded()

    def test_the_diffusions(self) -> None:
        self.assertGreater(len(self.cases.diffusions), 100)
        for case in self.cases.diffusions:
            with self.subTest(test=case.origin.test):
                shapes = {
                    layer.name: [
                        gdstk.Polygon(list(zip(p.x, p.y, strict=True)))
                        for p in layer.polygons
                    ]
                    for layer in case.layers
                }
                points = [(t.name, t.x, t.y) for t in case.transistors]
                found, raised = _raised(lambda: extraction._diffusions(shapes, points))
                self.assertEqual(raised, _expected(case))
                if found is not None:
                    given = [
                        (n, d.nrd, d.nrs, d.sa_nm, d.sb_nm, d.estimated, d.beyond)
                        for n, d in found.items()
                    ]
                    recorded = [
                        (f.name, f.nrd, f.nrs, f.sa_nm, f.sb_nm, f.estimated, f.beyond)
                        for f in case.figures
                    ]
                    self.assertEqual(
                        [repr(g) for g in given], [repr(r) for r in recorded]
                    )

    def test_the_strips(self) -> None:
        for case in self.cases.strips:
            with self.subTest(test=case.origin.test):
                cuts = [(c.distance, c.start, c.end) for c in case.cuts]
                depth = int(case.depth) if case.depth_is_int else case.depth
                found, raised = _raised(
                    lambda: extraction._strips(cuts, case.b0, case.b1, depth)
                )
                self.assertEqual(raised, _expected(case))
                if found is not None:
                    self.assertEqual(repr(found), repr(case.squares))

    def test_the_eliminations(self) -> None:
        for case in self.cases.eliminations:
            with self.subTest(test=case.origin.test):
                found, raised = _raised(
                    lambda: floating.eliminate(_parsed(case.netlist), set(case.kept))
                )
                self.assertEqual(raised, _expected(case))
                if found is not None:
                    spice, taken = found
                    self.assertEqual(
                        (spice.text(), taken.nodes, taken.pairs),
                        (case.eliminated, case.nodes, case.pairs),
                    )
                    self.assertEqual(spice == _parsed(case.netlist), case.unchanged)

    def test_the_named_nets_points_and_plates(self) -> None:
        for case in self.cases.named_nets:
            with self.subTest(test=case.origin.test):
                found, raised = _raised(
                    lambda: extraction._named_nets(
                        _parsed(case.netlist), case.ext, case.named_ext
                    )
                )
                self.assertEqual(raised, _expected(case))
                if found is not None:
                    self.assertEqual(found.text(), case.named)
        for case in self.cases.points:
            with self.subTest(test=case.origin.test):
                self.assertEqual(
                    extraction._points(
                        _parsed(case.netlist), case.res_ext, case.um_per_unit
                    ),
                    [(p.name, p.x, p.y) for p in case.points],
                )
        for case in self.cases.plate_points:
            with self.subTest(test=case.origin.test):
                self.assertEqual(
                    extraction._plate_points(
                        _parsed(case.netlist),
                        case.ext,
                        case.res_ext,
                        case.um_per_unit,
                        pdk_lib.load(case.pdk),
                    ),
                    {p.name: (p.x, p.y) for p in case.plates},
                )
        for case in self.cases.check_plates:
            with self.subTest(test=case.origin.test):
                plates = {p.name: (p.x, p.y) for p in case.plates}
                turned = [(b.x0, b.y0, b.x1, b.y1) for b in case.turned]
                _, raised = _raised(
                    lambda: extraction._check_plates(
                        _parsed(case.netlist), plates, turned, pdk_lib.load(case.pdk)
                    )
                )
                self.assertEqual(raised, _expected(case))

    def test_the_shapes(self) -> None:
        for case in self.cases.shapes:
            with (
                self.subTest(test=case.origin.test),
                tempfile.TemporaryDirectory() as work,
            ):
                gds = Path(work) / "flat.gds"
                gds.write_bytes(case.gds)
                layers = {la.name: (la.layer, la.datatype) for la in case.layers}
                found = extraction._shapes(gds, layers)
                self.assertEqual(
                    {
                        name: [
                            repr([[float(x), float(y)] for x, y in p.points])
                            for p in polygons
                        ]
                        for name, polygons in found.items()
                    },
                    {
                        layer.name: [
                            repr([[x, y] for x, y in zip(p.x, p.y, strict=True)])
                            for p in layer.polygons
                        ]
                        for layer in case.shapes
                    },
                )

    def test_the_flat_copies(self) -> None:
        for case in self.cases.flats:
            with (
                self.subTest(test=case.origin.test),
                tempfile.TemporaryDirectory() as work,
            ):
                gds = Path(work) / Path(case.gds_path).name
                if case.generated == "drift":
                    flat_parity_test._drift().write_gds(str(gds))
                else:
                    gds.write_bytes(case.gds)
                fill = (
                    {
                        (getattr(m, "from").layer, getattr(m, "from").datatype): (
                            m.to.layer,
                            m.to.datatype,
                        )
                        for m in case.fill_conductors
                    },
                    {(m.layer, m.datatype) for m in case.fill_marks},
                )
                pins = {(p.layer, p.datatype) for p in case.pin_layers}
                found, raised = _raised(
                    lambda: extraction._flat(
                        gds, Path(work) / "flat", case.nets, pin_layers=pins, fill=fill
                    )
                )
                # The words name the GDS's path, which was the recording's.
                expected = _expected(case)
                if raised is not None and expected is not None:
                    raised = (raised[0], raised[1].replace(str(gds), case.gds_path))
                self.assertEqual(raised, expected)
                if found is not None:
                    written = Path(found).read_bytes()
                    self.assertEqual(
                        (hashlib.sha256(written).hexdigest(), len(written)),
                        (case.flat_sha256, case.flat_length),
                    )


if __name__ == "__main__":
    unittest.main()
