# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The spec views (ledare/view/spec) of the OTA, held to the checks' own
reports: before layout, and after it beside before. Every measurement of a
report stands in the view's content, in the cell of its test's condition,
with its margins and its pass as the report records them, and in the page's
data, which the script draws the results from, with its value, margin and
pass; and each line's worst is the report's in both.

And the figures that the OTA's types show (figure.proto) are the reports':
the marker of each field that a figure places on an axis is the report's
value of the line that judges that field bare, at each condition, in the
axis's unit; of output_noise, the marker that ends the noise summed over its
band, and of dc_gain, the open-loop gain at the sweep's first frequency. The
limit that the page draws on that axis is the report's limit there, of a line
that judges its field as it is; a line that converts its field to dB, as
dc_gain's `amplitude_db(dc_gain.dc_gain)`, is marked so (`bc`) and has no
limit on the figure, as plain dB doesn't say which ratio it is of.

Arguments, each a runfile: `prelayout_view=` and `prelayout_page=` of the
view before layout alone (`<block>_<pdk>_prelayout_verification_view`), `report=` a
shard of the check before layout (more than once), and `view=`, `page=` and
`postlayout_report=` of the view of both checks (`<block>_<pdk>_verification_view`)
and the check after layout.
"""

import json
import math
import re
import sys
import unittest
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from python.runfiles import Runfiles

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec import spec_report_pb2
from ledare.spec.measurements import figure_pb2
from ledare.view.spec import bench_view_pb2


def _path(rlocation: str) -> Path:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    return Path(resolved)


def _page_data(page: str) -> dict[str, Any]:
    """The JSON that the page's script reads, the page's last, after its
    fixtures' views' and its layout's."""
    found = re.findall(r'<script type="application/json">(.*?)</script>', page, re.S)
    assert found, "no data in the page"
    return json.loads(found[-1])


class SpecViewBlocksTest(unittest.TestCase):
    _paths: dict[str, list[str]] = {}

    def _reports(self, key: str) -> list[spec_report_pb2.SpecReport]:
        return [
            text_format.Parse(_path(shard).read_text(), spec_report_pb2.SpecReport())
            for shard in self._paths[key]
        ]

    def _holds(
        self,
        view: bench_view_pb2.BenchView,
        results: bench_view_pb2.Results,
        shown: dict[str, Any],
        reports: list[spec_report_pb2.SpecReport],
    ) -> dict[tuple[str, str, int], Any]:
        """Every measurement of `reports` is its cell of `results`, the
        view's content, and of `shown`, the page's data of that check;
        returns each measurement by its test, label and condition."""
        by_cell: dict[tuple[str, str, int], Any] = {}
        lines = {(line.test, line.label): line for line in results.lines}
        page_lines = {(line["t"], line["l"]): line for line in shown["lines"]}
        conditions = {
            test.name: list(test.conditions.conditions) for test in view.tests
        }
        seen = 0
        for report in reports:
            for measurement in report.measurements:
                if measurement.condition.sample:
                    continue
                test = measurement.test.removeprefix("test_")
                line = lines[(test, measurement.label)]
                if measurement.HasField("group"):
                    # A group's measurement, of a reduction over the test's
                    # conditions, told by its mark: a place of its own in
                    # its line, never a condition's cell.
                    # Its place is found by the group's identity, its own
                    # conditions by the runner's indices.
                    places = [
                        group
                        for group in line.groups
                        if list(group.indices) == list(measurement.group.conditions)
                    ]
                    self.assertEqual(len(places), 1, f"{test}/{measurement.label}")
                    self.assertEqual(places[0].cell.margin, measurement.margin)
                    self.assertEqual(places[0].cell.passed, measurement.passed)
                    self.assertFalse(line.cells, f"{test}/{measurement.label}")
                    continue
                found = [
                    i
                    for i, c in enumerate(conditions[test])
                    if c.corner == measurement.condition.corner
                    and c.passive_corner == measurement.condition.passive_corner
                    and abs(c.temperature_c - measurement.condition.temperature.value)
                    < 1e-9
                    and abs(c.vdd - measurement.condition.vdd.value) < 1e-9
                ]
                self.assertEqual(len(found), 1, f"{test}/{measurement.label}")
                by_cell[(test, measurement.label, found[0])] = measurement
                cell = line.cells[found[0]]
                self.assertTrue(cell.measured)
                self.assertEqual(cell.passed, measurement.passed)
                self.assertEqual(cell.margin, measurement.margin)
                self.assertEqual(cell.relative_margin, measurement.relative_margin)
                # The page's cell: the view's value, in the line's unit, its
                # margin in that unit, to the six digits that the page keeps,
                # and the report's pass.
                page_cell = page_lines[(test, measurement.label)]["c"][found[0]]

                def kept(page: float, view: float) -> bool:
                    return math.isclose(page, view, rel_tol=1e-5, abs_tol=1e-300)

                self.assertTrue(kept(page_cell["v"], cell.value))
                self.assertTrue(kept(page_cell["mg"], cell.unit_margin))
                self.assertEqual(page_cell["ok"], int(measurement.passed))
                if not measurement.no_relative_margin:
                    self.assertTrue(kept(page_cell["rm"], measurement.relative_margin))
                seen += 1
            for summary in report.expectations:
                key = (summary.test.removeprefix("test_"), summary.label)
                line = lines[key]
                self.assertEqual(line.passed, summary.passed)
                if summary.worst.HasField("group"):
                    # Its worst, a group's place.
                    self.assertEqual(
                        line.groups[line.worst_group].cell.margin,
                        summary.worst.margin,
                    )
                    self.assertEqual(page_lines[key]["wg"], line.worst_group)
                else:
                    self.assertEqual(
                        line.cells[line.worst].margin, summary.worst.margin
                    )
                    self.assertEqual(page_lines[key]["w"], line.worst)
                self.assertEqual(page_lines[key]["p"], int(summary.passed))
        measured = sum(c.measured for line in results.lines for c in line.cells)
        self.assertEqual(seen, measured)
        self.assertGreater(seen, 100)
        return by_cell

    def _marker_is_the_reports(
        self,
        figure: figure_pb2.Figure,
        place: tuple[int, str],
        field: str,
        measurement: Any,
        where: tuple[str, int],
    ) -> str:
        """The one marker of `field` on `place`'s panel, `(panel, "x" or
        "y")`, stands on that axis at `measurement`'s value in the axis's
        unit, which it returns."""
        panel_index, side = place
        panel = figure.panels[panel_index]
        on_x = side == "x"
        axis = panel.x if on_x else panel.y
        (marker,) = [m for m in panel.markers if m.field == field]
        found = marker.x if on_x else marker.y
        wanted = value_in(
            Quantity(value=measurement.value, unit=measurement.unit), axis.unit
        )
        self.assertTrue(
            math.isclose(found, wanted, rel_tol=1e-9, abs_tol=1e-15),
            (*where, found, measurement.value),
        )
        return axis.unit

    def _figures_agree(
        self,
        results: bench_view_pb2.Results,
        shown: dict[str, Any],
        by_cell: dict[tuple[str, str, int], Any],
    ) -> None:
        """Each placed field's marker is the report's value, in the axis's
        unit; each limit that the page draws, of a line that judges its field
        as it is, the report's limit there; and a line that converts its field
        to dB is marked so and has no limit on the figure."""
        figures = {
            (f.test, f.condition, f.measure): f.figure
            for f in results.figures
            if f.HasField("figure")
        }
        markers = 0
        limits = 0
        limited = set()
        converted = set()
        for line in shown["lines"]:
            if "bc" in line:
                # Converted to dB: the field's figure still marks the
                # report's value at each condition, but draws no limit.
                self.assertNotIn("fl", line, line["l"])
                measure, field = line["bf"]
                converted.add(line["l"])
                for i in range(len(line["c"])):
                    figure = figures[(line["t"], i, measure)]
                    (place,) = [
                        (p.panel, "x" if p.axis == figure_pb2.Side.X else "y")
                        for p in figure.fields
                        if p.field == field
                    ]
                    self._marker_is_the_reports(
                        figure,
                        place,
                        field,
                        by_cell[(line["t"], line["l"], i)],
                        (line["l"], i),
                    )
                    markers += 1
                continue
            if "fl" not in line:
                continue
            measure, field = line["fl"]["m"], line["fl"]["f"]
            limited.add(line["l"])
            for i, places in enumerate(line["fl"]["at"]):
                figure = figures[(line["t"], i, measure)]
                # Each place of the field on its call's figure, by its panel
                # and its axis, as the figure places it.
                placed = [
                    (p.panel, "x" if p.axis == figure_pb2.Side.X else "y")
                    for p in figure.fields
                    if p.field == field
                ]
                self.assertEqual([(p[0], p[1]) for p in places], placed, (line["l"], i))
                (place,) = places
                panel_index, side, low, high = place
                measurement = by_cell[(line["t"], line["l"], i)]
                axis_unit = self._marker_is_the_reports(
                    figure, (panel_index, side), field, measurement, (line["l"], i)
                )

                def shown_in(
                    value: float, unit: str = measurement.unit, to: str = axis_unit
                ) -> float:
                    return value_in(Quantity(value=value, unit=unit), to)

                limit = measurement.limit
                expected = {
                    "at_least": (shown_in(limit.at_least), None),
                    "at_most": (None, shown_in(limit.at_most)),
                    "between": (
                        shown_in(limit.between.low),
                        shown_in(limit.between.high),
                    ),
                }[limit.WhichOneof("kind")]
                for drawn, wanted in zip((low, high), expected, strict=True):
                    if wanted is None:
                        self.assertIsNone(drawn, (line["l"], i))
                    else:
                        self.assertTrue(
                            math.isclose(drawn, wanted, rel_tol=1e-9),
                            (line["l"], i, drawn, wanted),
                        )
                markers += 1
                limits += 1
        self.assertEqual(
            limited,
            {
                "unity_gain_frequency",
                "phase_margin",
                "output_high",
                "output_low",
                "output_noise",
            },
        )
        self.assertEqual(converted, {"dc_gain"})
        self.assertEqual(limits, 5 * 15)
        self.assertEqual(markers, 6 * 15)

    def test_before_layout_every_measurement_is_its_cell(self) -> None:
        view = bench_view_pb2.BenchView.FromString(
            _path(self._paths["prelayout_view"][0]).read_bytes()
        )
        data = _page_data(
            _path(self._paths["prelayout_page"][0]).read_text(encoding="utf-8")
        )
        self.assertNotIn("x", data["results"])
        by_cell = self._holds(
            view, view.schematic, data["results"]["s"], self._reports("report")
        )
        self._figures_agree(view.schematic, data["results"]["s"], by_cell)

    def test_after_layout_each_check_is_its_reports(self) -> None:
        view = bench_view_pb2.BenchView.FromString(
            _path(self._paths["view"][0]).read_bytes()
        )
        data = _page_data(_path(self._paths["page"][0]).read_text(encoding="utf-8"))
        self.assertEqual(view.extracted.netlist, "extracted")
        for key, results, reports in (
            ("s", view.schematic, "report"),
            ("x", view.extracted, "postlayout_report"),
        ):
            by_cell = self._holds(
                view, results, data["results"][key], self._reports(reports)
            )
            self._figures_agree(results, data["results"][key], by_cell)

    def test_the_operating_points_are_the_checks_and_join_the_schematic(
        self,
    ) -> None:
        """Of every condition before layout and after it: the current that
        the snapshot of supply_current's call has of VDD is the line's
        value; the devices' noise powers make the total before layout, within
        the totals' precision, and no more than it after layout, which the
        wiring adds to; the nets inside the block have the same names in both
        checks; and after layout every schematic device has its entry."""
        view = bench_view_pb2.BenchView.FromString(
            _path(self._paths["view"][0]).read_bytes()
        )
        parts = {part.name for part in view.block_parts}
        self.assertEqual(parts, {"M1", "M2", "M3", "M4", "M5", "M6"})
        inner: dict[str, set[str]] = {}
        for key, results in (("s", view.schematic), ("x", view.extracted)):
            points = results.operating_points
            supply = next(
                line for line in results.lines if line.label == "supply_current"
            )
            calls = [
                c
                for c in points.calls
                if c.test == "operating_point" and c.measure == "supply_current"
            ]
            self.assertEqual(len(calls), len(supply.cells), key)
            for call in calls:
                snap = points.snapshots[call.snapshot]
                delivered = -snap.amps[list(snap.sources).index("vvdd")]
                cell = supply.cells[call.condition]
                value = value_in(Quantity(value=cell.value, unit=supply.unit), "A")
                self.assertAlmostEqual(
                    delivered / value, 1.0, places=9, msg=(key, call.condition)
                )
            noisy = [
                points.snapshots[c.noise]
                for c in points.calls
                if c.test == "noise" and c.noise >= 0
            ]
            self.assertEqual(len(noisy), 15, key)
            for snap in noisy:
                summed = sum(d.power for d in snap.noise.devices)
                # Every schematic MOSFET's share, none of them nothing, in
                # both checks: after layout the extraction's devices join
                # theirs, the wiring's the rest.
                self.assertEqual({d.part for d in snap.noise.devices}, parts, key)
                for device in snap.noise.devices:
                    self.assertGreater(device.power, 0.0, (key, device.part))
                if key == "s":
                    self.assertAlmostEqual(summed / snap.noise.output, 1.0, places=5)
                else:
                    self.assertLessEqual(summed, snap.noise.output * (1 + 1e-9))
            inner[key] = {
                net
                for snap in points.snapshots
                for net in snap.nets
                if net.startswith("xdut.")
            }
            if key == "x":
                for snap in points.snapshots:
                    self.assertEqual(snap.error, "")
                    self.assertEqual({d.part for d in snap.devices}, parts)
        self.assertEqual(inner["s"], inner["x"])
        self.assertEqual(inner["s"], {"xdut.tail", "xdut.x"})

    def test_a_line_of_each_judges_its_own_member(self) -> None:
        """The Miller OTA's `each({...})` lines after layout, `*_at_output_*`:
        each judges its own member, one measure, `low` or `high`, and its
        figure's marker of the member's field is the report's value at every
        condition. The phase margins, judged as they are, have their limits
        on the figure; the DC gains, which `amplitude_db(...)` converts to
        dB, are marked so (`bc`) and have none."""
        view = bench_view_pb2.BenchView.FromString(
            _path(self._paths["miller_view"][0]).read_bytes()
        )
        data = _page_data(
            _path(self._paths["miller_page"][0]).read_text(encoding="utf-8")
        )
        shown = data["results"]["x"]
        conditions = {
            test.name: list(test.conditions.conditions) for test in view.tests
        }
        by_cell: dict[tuple[str, str, int], Any] = {}
        for report in self._reports("miller_report"):
            for measurement in report.measurements:
                test = measurement.test.removeprefix("test_")
                if (
                    measurement.condition.sample
                    or "_at_output_" not in measurement.label
                ):
                    continue
                (index,) = [
                    i
                    for i, c in enumerate(conditions[test])
                    if c.corner == measurement.condition.corner
                    and c.passive_corner == measurement.condition.passive_corner
                    and abs(c.temperature_c - measurement.condition.temperature.value)
                    < 1e-9
                    and abs(c.vdd - measurement.condition.vdd.value) < 1e-9
                ]
                by_cell[(test, measurement.label, index)] = measurement
        self.assertEqual(len(by_cell), 4 * 225)
        figures = {
            (f.test, f.condition, f.measure): f.figure
            for f in view.extracted.figures
            if f.HasField("figure")
        }
        lines = [line for line in shown["lines"] if "_at_output_" in line["l"]]
        self.assertEqual(
            sorted(line["l"] for line in lines),
            [
                "dc_gain_at_output_high",
                "dc_gain_at_output_low",
                "phase_margin_at_output_high",
                "phase_margin_at_output_low",
            ],
        )
        for line in lines:
            end = line["l"].rsplit("_", 1)[1]
            field = line["l"].split("_at_output_")[0]
            self.assertEqual(line["sp"]["m"], [end], line["l"])
            self.assertEqual(line["bf"], [end, field])
            if field == "dc_gain":
                self.assertEqual(line.get("bc"), 1, line["l"])
                self.assertNotIn("fl", line, line["l"])
            else:
                self.assertNotIn("bc", line, line["l"])
                self.assertEqual(line["fl"]["m"], end, line["l"])
            for i in range(len(line["c"])):
                figure = figures[(line["t"], i, end)]
                (place,) = [p for p in figure.fields if p.field == field]
                panel = figure.panels[place.panel]
                on_x = place.axis == figure_pb2.Side.X
                axis = panel.x if on_x else panel.y
                (marker,) = [m for m in panel.markers if m.field == field]
                measurement = by_cell[(line["t"], line["l"], i)]
                wanted = value_in(
                    Quantity(value=measurement.value, unit=measurement.unit), axis.unit
                )
                self.assertTrue(
                    math.isclose(marker.x if on_x else marker.y, wanted, rel_tol=1e-9),
                    (line["l"], i),
                )

    def test_fragment_output_groups_are_composable_without_alpine(self) -> None:
        for key in ("prelayout_fragment", "fragment", "miller_fragment"):
            frag = _path(self._paths[key][0]).read_text(encoding="utf-8")
            self.assertFalse(frag.lstrip().startswith("<!DOCTYPE"), key)
            self.assertNotIn("Alpine has already been initialized", frag, key)
            self.assertIn('class="ledare-view bench-view"', frag, key)
            data = _page_data(frag)
            self.assertIn("s", data["results"], key)
            if key == "prelayout_fragment":
                self.assertNotIn("x", data["results"], key)
            else:
                self.assertIn("x", data["results"], key)

    def test_saved_curves_omitted_by_default_and_kept_in_saved_curves_output_group(
        self,
    ) -> None:
        default_data = _page_data(
            _path(self._paths["page"][0]).read_text(encoding="utf-8")
        )
        saved_html = _path(self._paths["saved_curves"][0]).read_text(encoding="utf-8")
        self.assertTrue(saved_html.lstrip().startswith("<!DOCTYPE html>"))
        self.assertEqual(saved_html.count("Alpine has already been initialized"), 1)
        saved_data = _page_data(saved_html)
        for stage in ("s", "x"):
            default_res = default_data["results"][stage]
            saved_res = saved_data["results"][stage]
            figure_calls = {
                k for k, v in default_res["fg"]["calls"].items() if "p" in v
            }
            self.assertTrue(figure_calls, stage)
            # Default page carries no `cv.calls` payload for any call with a figure,
            # and flags calls that saved analyses in `cv.om`.
            self.assertFalse(
                figure_calls & set(default_res["cv"]["calls"]),
                stage,
            )
            self.assertTrue(default_res["cv"].get("om"), stage)
            # The `saved_curves` page carries saved curves for figure calls and no `om`.
            self.assertTrue(
                figure_calls & set(saved_res["cv"]["calls"]),
                stage,
            )
            self.assertNotIn("om", saved_res["cv"], stage)


if __name__ == "__main__":
    remaining = [sys.argv[0]]
    for argument in sys.argv[1:]:
        key, _, value = argument.partition("=")
        if key in (
            "prelayout_view",
            "prelayout_page",
            "prelayout_fragment",
            "report",
            "view",
            "page",
            "fragment",
            "saved_curves",
            "postlayout_report",
            "miller_view",
            "miller_page",
            "miller_fragment",
            "miller_report",
        ):
            SpecViewBlocksTest._paths.setdefault(key, []).append(value)
        else:
            remaining.append(argument)
    unittest.main(argv=remaining)
