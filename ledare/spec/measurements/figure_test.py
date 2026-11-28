"""Figures that a measurement type shows (figure.py, figure.proto): its
helpers (`curve`, `points`, `marker`, `reference`, `place`, `panel`,
`figure`) and `check`'s validation against a type's result."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ledare.quantity.quantity import Quantity
from ledare.spec.measurements import figure
from ledare.spec.measurements.amplifier_offset_pb2 import AmplifierOffsetResult
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCycle,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.figure_pb2 import CurveKind, Side
from ledare.spec.measurements.figure_test_pb2 import (
    Group,
    NamedGroup,
    Nested,
    NestedResult,
    Span,
)
from ledare.spec.measurements.operating_point_pb2 import OperatingPointResult
from ledare.spec.measurements.output_noise_pb2 import OutputNoiseResult
from ledare.spec.measurements.switched_capacitor_step_pb2 import (
    SwitchedCapacitorStepResult,
)


def _offset_result(value: float = 1e-3, unit: str = "V") -> AmplifierOffsetResult:
    return AmplifierOffsetResult(offset=Quantity(value=value, unit=unit))


def _offset_figure(
    *,
    field: str = "offset",
    unit: str = "mV",
    side: str = "x",
    panel_index: int = 0,
    marker_value: Quantity | None = None,
    place_field: bool = True,
) -> figure.Figure:
    return figure.figure(
        [
            figure.panel(
                figure.axis("offset", unit),
                figure.axis("level", "V"),
                [figure.curve("trace", [0.0, 1.0], [1.0, 2.0])],
                markers=[
                    figure.marker(1.0, 2.0, "offset", field, value=marker_value),
                ],
                references=[figure.reference("y", 0.0, "0 V")],
            )
        ],
        "The offset is where the trace crosses.",
        [figure.place(field, panel_index, side)] if place_field else [],
    )


class HelpersTest(unittest.TestCase):
    def test_curve_and_points_differ_only_in_kind(self) -> None:
        line = figure.curve("fit", [0.0, 7.0], [-40e-6, 30e-6])
        discrete = figure.points("codes", [0.0, 7.0], [-40e-6, 30e-6])
        self.assertEqual(line.kind, CurveKind.CURVE_KIND_UNSPECIFIED)
        self.assertEqual(discrete.kind, CurveKind.POINTS)
        self.assertEqual(list(discrete.x), [0.0, 7.0])
        self.assertEqual(list(discrete.y), [-40e-6, 30e-6])
        # Leaving kind, key and collection unset on line curves adds no bytes on the wire.
        self.assertLess(
            len(line.SerializeToString()), len(discrete.SerializeToString())
        )
        keyed = figure.curve(
            "fit", [0.0, 7.0], [-40e-6, 30e-6], collection="outputs", key="outa"
        )
        self.assertFalse(line.HasField("key"))
        self.assertEqual(line.collection, "")
        self.assertTrue(keyed.HasField("key"))
        self.assertEqual(keyed.collection, "outputs")
        self.assertEqual(keyed.key, "outa")
        self.assertLess(len(line.SerializeToString()), len(keyed.SerializeToString()))
        empty_keyed = figure.points(
            "codes", [0.0, 7.0], [-40e-6, 30e-6], collection="outputs", key=""
        )
        self.assertTrue(empty_keyed.HasField("key"))
        self.assertEqual(empty_keyed.collection, "outputs")
        self.assertEqual(empty_keyed.key, "")

    def test_mismatched_lengths_and_unknown_side_are_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "2 x and 1 y"):
            figure.curve("bad", [0.0, 1.0], [0.0])
        with self.assertRaisesRegex(ValueError, "2 x and 1 y"):
            figure.points("bad", [0.0, 1.0], [0.0])
        with self.assertRaisesRegex(ValueError, "x or y"):
            figure.reference("z", 0.0, "bad")
        with self.assertRaisesRegex(ValueError, "x or y"):
            figure.place("offset", 0, "z")


class CheckTest(unittest.TestCase):
    def test_valid_placed_singular_quantity_and_marker_value_are_accepted(self) -> None:
        figure.check(_offset_figure(), _offset_result(), "AmplifierOffset")
        result = SwitchedCapacitorStepResult(
            slew_rising=Quantity(value=1e7, unit="V/s"),
            low=Quantity(value=0.0, unit="V"),
        )
        shown = figure.figure(
            [
                figure.panel(
                    figure.axis("time", "s"),
                    figure.axis("output", "V"),
                    [figure.points("samples", [0.0, 1e-9], [0.0, 1.0])],
                    markers=[
                        figure.marker(
                            0.5e-9,
                            0.5,
                            "slew",
                            "slew_rising",
                            value=Quantity(value=10.0, unit="V/us"),
                        )
                    ],
                )
            ],
            "Samples against time.",
            [figure.place("low", 0, "y")],
        )
        figure.check(shown, result, "SwitchedCapacitorStep")

    def test_invalid_singular_places_and_markers_are_refused(self) -> None:
        result = _offset_result()
        with self.assertRaisesRegex(ValueError, "names 'missing'"):
            figure.check(_offset_figure(field="missing"), result, "T")
        with self.assertRaisesRegex(ValueError, "leaves unset"):
            figure.check(_offset_figure(), AmplifierOffsetResult(), "T")
        with self.assertRaisesRegex(ValueError, "no panel 1"):
            figure.check(_offset_figure(panel_index=1), result, "T")
        bad_axis = _offset_figure()
        bad_axis.fields[0].axis = Side.SIDE_UNSPECIFIED
        with self.assertRaisesRegex(ValueError, "on no axis"):
            figure.check(bad_axis, result, "T")
        with self.assertRaisesRegex(ValueError, "on an axis in Hz"):
            figure.check(_offset_figure(unit="Hz"), result, "T")
        with self.assertRaisesRegex(ValueError, "field that it doesn't place"):
            figure.check(
                _offset_figure(
                    marker_value=Quantity(value=1.0, unit="mV"), place_field=True
                ),
                result,
                "T",
            )
        # A marker of a field that its panel places on no axis says nothing
        # of the field's value, wherever it stands.
        with self.assertRaisesRegex(ValueError, "gives no value of it"):
            figure.check(_offset_figure(place_field=False), result, "T")
        with self.assertRaisesRegex(ValueError, "gives a value of no field"):
            figure.check(
                _offset_figure(
                    field="",
                    marker_value=Quantity(value=1.0, unit="mV"),
                    place_field=False,
                ),
                result,
                "T",
            )
        with self.assertRaisesRegex(ValueError, "gives offset in 'Hz'"):
            figure.check(
                _offset_figure(
                    marker_value=Quantity(value=1.0, unit="Hz"), place_field=False
                ),
                result,
                "T",
            )
        # A key (including empty string) on a singular field or with no field is refused.
        for bad_key in ("0", ""):
            bad = _offset_figure()
            bad.panels[0].markers[0].key = bad_key
            with self.assertRaisesRegex(ValueError, "no collection"):
                figure.check(bad, result, "T")
            orphan = figure.figure(
                [
                    figure.panel(
                        figure.axis("x", "1"),
                        figure.axis("y", "V"),
                        [figure.points("p", [0.0], [1.0])],
                        markers=[figure.marker(0.0, 1.0, "a", key=bad_key)],
                    )
                ],
                "Orphan key.",
            )
            with self.assertRaisesRegex(ValueError, "with no field"):
                figure.check(orphan, result, "T")

        # A singular marker whose coordinate or explicit value disagrees with
        # the result is refused; a float round-trip within tolerance passes.
        wrong_coord = _offset_figure()
        wrong_coord.panels[0].markers[0].x = 2.0
        with self.assertRaisesRegex(ValueError, "marks 'offset' at 2.0 mV, not 1.0 mV"):
            figure.check(wrong_coord, result, "T")
        wrong_val = _offset_figure(
            marker_value=Quantity(value=2.0, unit="mV"), place_field=False
        )
        with self.assertRaisesRegex(ValueError, "gives 'offset' as 2.0 mV, not 1.0 mV"):
            figure.check(wrong_val, result, "T")
        near_coord = _offset_figure()
        near_coord.panels[0].markers[0].x = 1.0 + 1e-11
        figure.check(near_coord, result, "T")
        near_zero = _offset_figure()
        near_zero.panels[0].markers[0].x = 1e-16
        figure.check(near_zero, _offset_result(0.0, "V"), "T")

    def test_placed_repeated_and_map_collections_and_member_markers(self) -> None:
        # Repeated Quantity: OutputNoiseResult.output_density.
        noise = OutputNoiseResult(
            output_density=[
                Quantity(value=1e-8, unit="V/Hz^(1/2)"),
                Quantity(value=2e-8, unit="V/Hz^(1/2)"),
            ]
        )
        noise_fig = figure.figure(
            [
                figure.panel(
                    figure.axis("spot", "1"),
                    figure.axis("density", "nV/Hz^(1/2)"),
                    [figure.points("spots", [0.0, 1.0], [10.0, 20.0])],
                    markers=[
                        figure.marker(0.0, 10.0, "s0", "output_density", key="0"),
                        figure.marker(1.0, 20.0, "s1", "output_density", key="1"),
                    ],
                )
            ],
            "Spot densities.",
            [figure.place("output_density", 0, "y")],
        )
        figure.check(noise_fig, noise, "OutputNoise")

        # Map<string, Quantity>: OperatingPointResult.voltages (including an
        # empty map key "") and unplaced currents with value.
        op = OperatingPointResult(
            voltages={
                "": Quantity(value=0.9, unit="V"),
                "out": Quantity(value=1.2, unit="V"),
                "bias": Quantity(value=0.6, unit="V"),
            },
            currents={"vdd": Quantity(value=45e-6, unit="A")},
        )
        empty_marker = figure.marker(2.0, 900.0, "default", "voltages", key="")
        self.assertTrue(empty_marker.HasField("key"))
        self.assertEqual(empty_marker.key, "")
        op_fig = figure.figure(
            [
                figure.panel(
                    figure.axis("net", "1"),
                    figure.axis("voltage", "mV"),
                    [figure.points("nets", [0.0, 1.0, 2.0], [1200.0, 600.0, 900.0])],
                    markers=[
                        figure.marker(0.0, 1200.0, "out", "voltages", key="out"),
                        empty_marker,
                        figure.marker(
                            0.5,
                            900.0,
                            "vdd",
                            "currents",
                            value=Quantity(value=45.0, unit="uA"),
                            key="vdd",
                        ),
                    ],
                )
            ],
            "Node voltages.",
            [figure.place("voltages", 0, "y")],
        )
        figure.check(op_fig, op, "OperatingPoint")

    def test_invalid_collection_places_and_member_markers_are_refused(self) -> None:
        noise = OutputNoiseResult(
            output_density=[Quantity(value=1e-8, unit="V/Hz^(1/2)")],
        )
        op = OperatingPointResult(voltages={"out": Quantity(value=1.2, unit="V")})

        # Empty repeated / empty map cannot be placed.
        with self.assertRaisesRegex(ValueError, "leaves empty"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"), figure.axis("y", "V/Hz^(1/2)"), []
                        )
                    ],
                    "Empty.",
                    [figure.place("output_density", 0, "y")],
                ),
                OutputNoiseResult(),
                "OutputNoise",
            )
        with self.assertRaisesRegex(ValueError, "leaves empty"):
            figure.check(
                figure.figure(
                    [figure.panel(figure.axis("x", "1"), figure.axis("y", "V"), [])],
                    "Empty.",
                    [figure.place("voltages", 0, "y")],
                ),
                OperatingPointResult(),
                "OperatingPoint",
            )

        # Non-quantity repeated field refused.
        with self.assertRaisesRegex(ValueError, "no quantity"):
            figure.check(
                figure.figure(
                    [figure.panel(figure.axis("x", "1"), figure.axis("y", "1"), [])],
                    "Raw doubles.",
                    [figure.place("x", 0, "y")],
                ),
                figure.curve("c", [1.0, 2.0], [3.0, 4.0]),
                "RawDoubles",
            )

        # Incompatible axis unit on collection element refused.
        with self.assertRaisesRegex(ValueError, "on an axis in A"):
            figure.check(
                figure.figure(
                    [figure.panel(figure.axis("x", "1"), figure.axis("y", "A"), [])],
                    "Wrong unit.",
                    [figure.place("voltages", 0, "y")],
                ),
                op,
                "OperatingPoint",
            )

        # Unset Quantity inside a collection refused.
        with self.assertRaisesRegex(ValueError, "unset quantity"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"), figure.axis("y", "V/Hz^(1/2)"), []
                        )
                    ],
                    "Unset item.",
                    [figure.place("output_density", 0, "y")],
                ),
                OutputNoiseResult(output_density=[Quantity()]),
                "OutputNoise",
            )

        # Collection marker without key refused.
        with self.assertRaisesRegex(ValueError, "with no key"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "V"),
                            [],
                            markers=[figure.marker(0.0, 1.2, "v", "voltages")],
                        )
                    ],
                    "No key.",
                ),
                op,
                "OperatingPoint",
            )

        # Missing map key, non-decimal repeated key, leading zero, out of range.
        for bad_key, msg in (("missing", "doesn't have"),):
            with self.assertRaisesRegex(ValueError, msg):
                figure.check(
                    figure.figure(
                        [
                            figure.panel(
                                figure.axis("x", "1"),
                                figure.axis("y", "V"),
                                [],
                                markers=[
                                    figure.marker(
                                        0.0, 1.2, "v", "voltages", key=bad_key
                                    )
                                ],
                            )
                        ],
                        "Bad map key.",
                    ),
                    op,
                    "OperatingPoint",
                )
        for bad_key, msg in (
            ("abc", "no decimal index"),
            ("-1", "no decimal index"),
            ("00", "no decimal index"),
            ("1", "out of 1"),
        ):
            with self.subTest(bad_key=bad_key):
                with self.assertRaisesRegex(ValueError, msg):
                    figure.check(
                        figure.figure(
                            [
                                figure.panel(
                                    figure.axis("x", "1"),
                                    figure.axis("y", "V/Hz^(1/2)"),
                                    [],
                                    markers=[
                                        figure.marker(
                                            0.0,
                                            1e-8,
                                            "d",
                                            "output_density",
                                            key=bad_key,
                                        )
                                    ],
                                )
                            ],
                            "Bad list key.",
                        ),
                        noise,
                        "OutputNoise",
                    )

        # Marker.value on a placed collection or incompatible unit refused.
        with self.assertRaisesRegex(ValueError, "field that it doesn't place"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "V"),
                            [],
                            markers=[
                                figure.marker(
                                    0.0,
                                    1.2,
                                    "out",
                                    "voltages",
                                    value=Quantity(value=1.2, unit="V"),
                                    key="out",
                                )
                            ],
                        )
                    ],
                    "Placed and valued.",
                    [figure.place("voltages", 0, "y")],
                ),
                op,
                "OperatingPoint",
            )
        with self.assertRaisesRegex(ValueError, "gives voltages in 'A'"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.0,
                                    1.2,
                                    "out",
                                    "voltages",
                                    value=Quantity(value=1.2, unit="A"),
                                    key="out",
                                )
                            ],
                        )
                    ],
                    "Bad value unit.",
                ),
                op,
                "OperatingPoint",
            )

        # Keyed marker coordinate or explicit value disagreeing with its member is refused.
        with self.assertRaisesRegex(
            ValueError, r"marks 'voltages'\['out'\] at 0\.1 V, not 1\.2 V"
        ):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "V"),
                            [],
                            markers=[
                                figure.marker(0.0, 0.1, "out", "voltages", key="out")
                            ],
                        )
                    ],
                    "Wrong placed map marker.",
                    [figure.place("voltages", 0, "y")],
                ),
                op,
                "OperatingPoint",
            )
        with self.assertRaisesRegex(
            ValueError,
            r"marks 'output_density'\['0'\] at 20\.0 nV/Hz\^\(1/2\), not 10\.0 nV/Hz\^\(1/2\)",
        ):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "nV/Hz^(1/2)"),
                            [],
                            markers=[
                                figure.marker(
                                    0.0, 20.0, "s0", "output_density", key="0"
                                )
                            ],
                        )
                    ],
                    "Wrong placed list marker.",
                    [figure.place("output_density", 0, "y")],
                ),
                noise,
                "OutputNoise",
            )
        with self.assertRaisesRegex(
            ValueError, r"gives 'voltages'\['out'\] as 500\.0 mV, not 1200\.0 mV"
        ):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("x", "1"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.0,
                                    0.0,
                                    "out",
                                    "voltages",
                                    value=Quantity(value=500.0, unit="mV"),
                                    key="out",
                                )
                            ],
                        )
                    ],
                    "Wrong explicit value.",
                ),
                op,
                "OperatingPoint",
            )

    def test_dotted_paths_through_repeated_map_and_singular_messages(self) -> None:
        # Repeated message: ComparatorCyclesResult.cycles.decision_time and cycles.energy.
        cycles = ComparatorCyclesResult(
            cycles=[
                ComparatorCycle(
                    decision_time=Quantity(value=1.2e-9, unit="s"),
                    energy=Quantity(value=50e-15, unit="J"),
                ),
                ComparatorCycle(
                    decision_time=Quantity(value=1.5e-9, unit="s"),
                    energy=Quantity(value=60e-15, unit="J"),
                ),
            ]
        )
        cycles_fig = figure.figure(
            [
                figure.panel(
                    figure.axis("cycle", "1"),
                    figure.axis("decision time", "ns"),
                    [
                        figure.points("decision time", [0.0, 1.0], [1.2, 1.5]),
                        figure.curve(
                            "c0", [0.0, 1.0], [1.2, 1.5], collection="cycles", key="0"
                        ),
                    ],
                    markers=[
                        figure.marker(0.0, 1.2, "c0", "cycles.decision_time", key="0"),
                        figure.marker(1.0, 1.5, "c1", "cycles.decision_time", key="1"),
                        figure.marker(
                            0.0,
                            1.2,
                            "e0",
                            "cycles.energy",
                            value=Quantity(value=50.0, unit="fJ"),
                            key="0",
                        ),
                    ],
                )
            ],
            "Cycle decision times.",
            [figure.place("cycles.decision_time", 0, "y")],
        )
        figure.check(cycles_fig, cycles, "ComparatorCycles")

        # Repeated quantity and map of quantities as keyed-curve collections.
        noise = OutputNoiseResult(
            output_density=[Quantity(value=1e-8, unit="V/Hz^(1/2)")]
        )
        figure.check(
            figure.figure(
                [
                    figure.panel(
                        figure.axis("spot", "1"),
                        figure.axis("density", "nV/Hz^(1/2)"),
                        [
                            figure.curve(
                                "s0",
                                [0.0, 1.0],
                                [10.0, 10.0],
                                collection="output_density",
                                key="0",
                            )
                        ],
                    )
                ],
                "Spot densities.",
            ),
            noise,
            "OutputNoise",
        )
        op = OperatingPointResult(
            voltages={
                "": Quantity(value=0.9, unit="V"),
                "out": Quantity(value=1.2, unit="V"),
            }
        )
        figure.check(
            figure.figure(
                [
                    figure.panel(
                        figure.axis("x", "1"),
                        figure.axis("voltage", "V"),
                        [
                            figure.curve(
                                "def",
                                [0.0, 1.0],
                                [0.9, 0.9],
                                collection="voltages",
                                key="",
                            ),
                            figure.curve(
                                "out",
                                [0.0, 1.0],
                                [1.2, 1.2],
                                collection="voltages",
                                key="out",
                            ),
                        ],
                    )
                ],
                "Voltages.",
            ),
            op,
            "OperatingPoint",
        )

        # Map of messages (including empty map key ""), singular submessage,
        # map inside a singular submessage, and two collections sharing a key.
        nested = NestedResult(
            outputs={
                "": Span(
                    low=Quantity(value=0.1, unit="V"),
                    high=Quantity(value=1.5, unit="V"),
                ),
                "outa": Span(
                    low=Quantity(value=0.25, unit="V"),
                    high=Quantity(value=1.6, unit="V"),
                ),
            },
            nested=Nested(
                gain=Quantity(value=0.98, unit="V/V"),
                outputs={
                    "outb": Span(low=Quantity(value=0.3, unit="V")),
                },
            ),
            alt_outputs={
                "outa": Span(
                    low=Quantity(value=0.4, unit="V"),
                    high=Quantity(value=1.4, unit="V"),
                ),
            },
        )
        nested_fig = figure.figure(
            [
                figure.panel(
                    figure.axis("output voltage", "mV"),
                    figure.axis("gain", "V/V"),
                    [
                        figure.curve(
                            "default",
                            [0.0, 1500.0],
                            [0.98, 0.98],
                            collection="outputs",
                            key="",
                        ),
                        figure.curve(
                            "outa",
                            [0.0, 1600.0],
                            [0.98, 0.98],
                            collection="outputs",
                            key="outa",
                        ),
                        figure.curve(
                            "nested outb",
                            [0.0, 1600.0],
                            [0.98, 0.98],
                            collection="nested.outputs",
                            key="outb",
                        ),
                        figure.curve(
                            "alt outa",
                            [0.0, 1400.0],
                            [0.98, 0.98],
                            collection="alt_outputs",
                            key="outa",
                        ),
                    ],
                    markers=[
                        figure.marker(100.0, 0.98, "def", "outputs.low", key=""),
                        figure.marker(250.0, 0.98, "outa", "outputs.low", key="outa"),
                        figure.marker(
                            1600.0,
                            0.98,
                            "outa hi",
                            "outputs.high",
                            value=Quantity(value=1.6, unit="V"),
                            key="outa",
                        ),
                        figure.marker(300.0, 0.98, "gain", "nested.gain"),
                        figure.marker(
                            300.0, 0.98, "outb", "nested.outputs.low", key="outb"
                        ),
                        figure.marker(
                            400.0, 0.98, "alt", "alt_outputs.low", key="outa"
                        ),
                    ],
                )
            ],
            "Nested outputs.",
            [
                figure.place("outputs.low", 0, "x"),
                figure.place("nested.gain", 0, "y"),
                figure.place("nested.outputs.low", 0, "x"),
                figure.place("alt_outputs.low", 0, "x"),
            ],
        )
        figure.check(nested_fig, nested, "Nested")

    def test_invalid_dotted_paths_and_curve_keys_are_refused(self) -> None:
        nested = NestedResult(
            outputs={
                "outa": Span(
                    low=Quantity(value=0.25, unit="V"),
                    high=Quantity(value=1.6, unit="V"),
                    samples=[Quantity(value=0.5, unit="V")],
                    note="ok",
                ),
            },
            nested=Nested(
                gain=Quantity(value=0.98, unit="V/V"),
                outputs={"outb": Span(low=Quantity(value=0.3, unit="V"))},
            ),
            groups=[Group(items=[Quantity(value=1e-6, unit="A")])],
            by_code={0: Span(low=Quantity(value=0.2, unit="V"))},
            alt_outputs={"outa": Span(low=Quantity(value=0.4, unit="V"))},
        )
        cycles = ComparatorCyclesResult(
            cycles=[ComparatorCycle(decision_time=Quantity(value=1.0e-9, unit="s"))]
        )

        def panel_with(
            *,
            places: Sequence[figure.FieldPlace] = (),
            markers: Sequence[figure.Marker] = (),
            curves: Sequence[figure.Curve] = (),
            x_unit: str = "V",
            y_unit: str = "1",
        ) -> figure.Figure:
            return figure.figure(
                [
                    figure.panel(
                        figure.axis("x", x_unit),
                        figure.axis("y", y_unit),
                        list(curves),
                        markers=list(markers),
                    )
                ],
                "Check.",
                list(places),
            )

        # Malformed paths, non-quantity terminals, non-string map keys, and
        # paths crossing two collections are refused.
        for bad_path, regex in (
            ("", "no quantity"),
            (".outputs", "no quantity"),
            ("outputs.", "no quantity"),
            ("outputs..low", "no quantity"),
            ("outputs.missing", "no quantity"),
            ("outputs.note", "no quantity"),
            ("by_code.low", "no quantity"),
            ("outputs.samples", "more than one collection"),
            ("groups.items", "more than one collection"),
        ):
            with self.subTest(bad_path=bad_path):
                with self.assertRaisesRegex(ValueError, regex):
                    figure.check(
                        panel_with(places=[figure.place(bad_path, 0, "x")]),
                        nested,
                        "Nested",
                    )

        # Missing map key, missing repeated-message index, unset member quantity,
        # unset intermediate singular message, incompatible unit, wrong coordinate.
        with self.assertRaisesRegex(ValueError, "doesn't have"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.low", 0, "x")],
                    markers=[figure.marker(0.25, 0.0, "m", "outputs.low", key="outb")],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "out of 1"):
            figure.check(
                panel_with(
                    places=[figure.place("cycles.decision_time", 0, "x")],
                    markers=[
                        figure.marker(1.0, 0.0, "c", "cycles.decision_time", key="1")
                    ],
                    x_unit="ns",
                ),
                cycles,
                "ComparatorCycles",
            )
        with self.assertRaisesRegex(ValueError, "with no key"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.low", 0, "x")],
                    markers=[figure.marker(0.25, 0.0, "m", "outputs.low")],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "no collection"):
            figure.check(
                panel_with(
                    places=[figure.place("nested.gain", 0, "y")],
                    markers=[figure.marker(0.0, 0.98, "g", "nested.gain", key="0")],
                    y_unit="V/V",
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "unset quantity"):
            partial = NestedResult(
                outputs={"outa": Span(low=Quantity(value=0.25, unit="V"))}
            )
            figure.check(
                panel_with(places=[figure.place("outputs.high", 0, "x")]),
                partial,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "leaves unset"):
            figure.check(
                panel_with(places=[figure.place("nested.gain", 0, "y")], y_unit="V/V"),
                NestedResult(),
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "on an axis in A"):
            figure.check(
                panel_with(places=[figure.place("outputs.low", 0, "x")], x_unit="A"),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(
            ValueError, r"marks 'outputs\.low'\['outa'\] at 0\.9 V, not 0\.25 V"
        ):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.low", 0, "x")],
                    markers=[figure.marker(0.9, 0.0, "m", "outputs.low", key="outa")],
                ),
                nested,
                "Nested",
            )

        # Curve.key without Curve.collection, and Curve.collection without
        # Curve.key, are both refused.
        for bad_key in ("outa", ""):
            with self.assertRaisesRegex(ValueError, "with no collection"):
                figure.check(
                    panel_with(
                        places=[figure.place("outputs.low", 0, "x")],
                        curves=[
                            figure.curve("outa", [0.0, 1.0], [0.0, 1.0], key=bad_key)
                        ],
                    ),
                    nested,
                    "Nested",
                )
        with self.assertRaisesRegex(ValueError, "with no key"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.low", 0, "x")],
                    curves=[
                        figure.curve(
                            "outa", [0.0, 1.0], [0.0, 1.0], collection="outputs"
                        )
                    ],
                ),
                nested,
                "Nested",
            )
        # Non-collection paths, malformed paths, non-string maps, and paths past
        # a collection are refused on Curve.collection.
        for bad_col in (
            ".outputs",
            "outputs.",
            "outputs..low",
            "missing",
            "nested",
            "nested.gain",
            "outputs.low",
            "outputs.samples",
            "groups.items",
            "by_code",
        ):
            with self.subTest(bad_col=bad_col):
                with self.assertRaisesRegex(ValueError, "no collection"):
                    figure.check(
                        panel_with(
                            curves=[
                                figure.curve(
                                    "c",
                                    [0.0, 1.0],
                                    [0.0, 1.0],
                                    collection=bad_col,
                                    key="outa",
                                )
                            ]
                        ),
                        nested,
                        "Nested",
                    )
        # Repeated scalar field is no collection of messages or quantities.
        with self.assertRaisesRegex(ValueError, "no collection"):
            figure.check(
                panel_with(
                    curves=[
                        figure.curve(
                            "c", [0.0, 1.0], [0.0, 1.0], collection="x", key="0"
                        )
                    ],
                    x_unit="1",
                ),
                figure.curve("r", [1.0, 2.0], [3.0, 4.0]),
                "RawDoubles",
            )
        # Unset intermediate singular message is refused.
        with self.assertRaisesRegex(ValueError, "leaves unset"):
            figure.check(
                panel_with(
                    curves=[
                        figure.curve(
                            "c",
                            [0.0, 1.0],
                            [0.0, 1.0],
                            collection="nested.outputs",
                            key="outb",
                        )
                    ]
                ),
                NestedResult(),
                "Nested",
            )
        # Key missing from the curve's own collection is refused even when
        # another placed collection in the same figure holds that key.
        with self.assertRaisesRegex(ValueError, "doesn't have"):
            figure.check(
                panel_with(
                    places=[
                        figure.place("outputs.low", 0, "x"),
                        figure.place("nested.outputs.low", 0, "x"),
                    ],
                    curves=[
                        figure.curve(
                            "wrong",
                            [0.0, 1.0],
                            [0.0, 1.0],
                            collection="outputs",
                            key="outb",
                        )
                    ],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "doesn't have"):
            figure.check(
                panel_with(
                    places=[
                        figure.place("outputs.low", 0, "x"),
                        figure.place("nested.outputs.low", 0, "x"),
                    ],
                    curves=[
                        figure.curve(
                            "wrong",
                            [0.0, 1.0],
                            [0.0, 1.0],
                            collection="nested.outputs",
                            key="outa",
                        )
                    ],
                ),
                nested,
                "Nested",
            )
        # Repeated collection curve keys must be canonical decimal indices in range.
        for bad_idx, regex in (
            ("abc", "no decimal index"),
            ("-1", "no decimal index"),
            ("00", "no decimal index"),
            ("1", "out of 1"),
        ):
            with self.subTest(bad_idx=bad_idx):
                with self.assertRaisesRegex(ValueError, regex):
                    figure.check(
                        panel_with(
                            curves=[
                                figure.curve(
                                    "c",
                                    [0.0, 1.0],
                                    [0.0, 1.0],
                                    collection="cycles",
                                    key=bad_idx,
                                )
                            ]
                        ),
                        cycles,
                        "ComparatorCycles",
                    )

    def test_indexed_repeated_fields_after_a_free_collection(self) -> None:
        # Map of messages with repeated quantities (one member holding two,
        # another holding none), nested map, repeated message with repeated
        # quantities, and nested indexed repeated messages.
        nested = NestedResult(
            outputs={
                "outa": Span(
                    low=Quantity(value=0.25, unit="V"),
                    samples=[
                        Quantity(value=0.5, unit="V"),
                        Quantity(value=0.75, unit="V"),
                    ],
                    steps=[
                        Span(
                            low=Quantity(value=0.1, unit="V"),
                            samples=[
                                Quantity(value=0.2, unit="V"),
                                Quantity(value=0.3, unit="V"),
                            ],
                        )
                    ],
                    detail=Span(samples=[Quantity(value=0.4, unit="V")]),
                ),
                # An output with no fractional figures leaves its repeated
                # fields empty while other outputs hold them.
                "outb": Span(low=Quantity(value=0.3, unit="V")),
            },
            nested=Nested(
                outputs={
                    "outc": Span(samples=[Quantity(value=0.6, unit="V")]),
                }
            ),
            groups=[
                Group(items=[Quantity(value=1e-6, unit="A")]),
                Group(items=[]),
            ],
        )
        shown = figure.figure(
            [
                figure.panel(
                    figure.axis("sample", "mV"),
                    figure.axis("current", "uA"),
                    [
                        figure.curve(
                            "outa",
                            [0.0, 800.0],
                            [1.0, 1.0],
                            collection="outputs",
                            key="outa",
                        )
                    ],
                    markers=[
                        figure.marker(
                            500.0, 1.0, "s0", "outputs.samples[0]", key="outa"
                        ),
                        figure.marker(
                            750.0, 1.0, "s1", "outputs.samples[1]", key="outa"
                        ),
                        figure.marker(
                            100.0,
                            1.0,
                            "step0",
                            "outputs.steps[0].low",
                            key="outa",
                        ),
                        figure.marker(
                            300.0,
                            1.0,
                            "step0 s1",
                            "outputs.steps[0].samples[1]",
                            value=Quantity(value=300.0, unit="mV"),
                            key="outa",
                        ),
                        figure.marker(
                            400.0, 1.0, "det0", "outputs.detail.samples[0]", key="outa"
                        ),
                        figure.marker(
                            600.0, 1.0, "outc", "nested.outputs.samples[0]", key="outc"
                        ),
                        figure.marker(0.0, 1.0, "g0", "groups.items[0]", key="0"),
                    ],
                )
            ],
            "Indexed members after a collection.",
            [
                figure.place("outputs.samples[0]", 0, "x"),
                figure.place("outputs.samples[1]", 0, "x"),
                figure.place("outputs.steps[0].low", 0, "x"),
                figure.place("outputs.detail.samples[0]", 0, "x"),
                figure.place("nested.outputs.samples[0]", 0, "x"),
                figure.place("groups.items[0]", 0, "y"),
            ],
        )
        figure.check(shown, nested, "Nested")

    def test_invalid_indexed_paths_are_refused(self) -> None:
        nested = NestedResult(
            outputs={
                "outa": Span(
                    low=Quantity(value=0.25, unit="V"),
                    samples=[Quantity(value=0.5, unit="V")],
                    note="ok",
                    steps=[
                        Span(
                            low=Quantity(value=0.1, unit="V"),
                            samples=[Quantity(value=0.2, unit="V")],
                        )
                    ],
                    sub={"k": Quantity(value=0.4, unit="V")},
                ),
                "outb": Span(low=Quantity(value=0.3, unit="V")),
            },
            nested=Nested(gain=Quantity(value=0.98, unit="V/V")),
            groups=[Group(items=[Quantity(value=1e-6, unit="A")])],
        )
        noise = OutputNoiseResult(
            output_density=[Quantity(value=1e-8, unit="V/Hz^(1/2)")]
        )

        def panel_with(
            *,
            places: Sequence[figure.FieldPlace] = (),
            markers: Sequence[figure.Marker] = (),
            x_unit: str = "V",
        ) -> figure.Figure:
            return figure.figure(
                [
                    figure.panel(
                        figure.axis("x", x_unit),
                        figure.axis("y", "1"),
                        [],
                        markers=list(markers),
                    )
                ],
                "Check.",
                list(places),
            )

        # Two free collections, indexing before a collection, indexing a
        # singular or map field, and non-canonical indices are refused.
        for bad_path, regex in (
            ("outputs.samples", "more than one collection"),
            ("outputs.steps[0].samples", "more than one collection"),
            ("outputs.sub", "more than one collection"),
            ("groups.items", "more than one collection"),
            ("groups[0].items[0]", "before any collection"),
            ("outputs.low[0]", "no repeated field"),
            ("outputs[0].low", "no repeated field"),
            ("outputs.sub[0]", "no repeated field"),
            ("nested.gain[0]", "no repeated field"),
            ("outputs.note[0]", "no quantity"),
            ("outputs.steps[0]", "no quantity"),
            ("outputs.samples[-1]", "non-negative decimal integer"),
            ("outputs.samples[00]", "non-negative decimal integer"),
            ("outputs.samples[01]", "non-negative decimal integer"),
            ("outputs.samples[abc]", "non-negative decimal integer"),
            ("outputs.samples[1:]", "non-negative decimal integer"),
            ("outputs.samples[]", "non-negative decimal integer"),
            ("outputs.samples[0][1]", "non-negative decimal integer"),
            ("outputs.samples[0]x", "non-negative decimal integer"),
            ("outputs.samples]", "non-negative decimal integer"),
            ("[0]", "non-negative decimal integer"),
        ):
            with self.subTest(bad_path=bad_path):
                with self.assertRaisesRegex(ValueError, regex):
                    figure.check(
                        panel_with(places=[figure.place(bad_path, 0, "x")]),
                        nested,
                        "Nested",
                    )

        # Indexing a top-level repeated quantity before any collection is refused.
        with self.assertRaisesRegex(ValueError, "before any collection"):
            figure.check(
                panel_with(
                    places=[figure.place("output_density[0]", 0, "x")],
                    x_unit="V/Hz^(1/2)",
                ),
                noise,
                "OutputNoise",
            )

        # Out-of-range index held by no member of the free collection is refused.
        with self.assertRaisesRegex(ValueError, "no member of its result holds"):
            figure.check(
                panel_with(places=[figure.place("outputs.samples[1]", 0, "x")]),
                nested,
                "Nested",
            )

        # Unset quantity at a present indexed element is refused.
        with self.assertRaisesRegex(ValueError, "unset quantity"):
            unset_sample = NestedResult(
                outputs={"outa": Span(samples=[Quantity()])},
            )
            figure.check(
                panel_with(places=[figure.place("outputs.samples[0]", 0, "x")]),
                unset_sample,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "unset quantity"):
            unset_after_index = NestedResult(
                outputs={"outa": Span(steps=[Span()])},
            )
            figure.check(
                panel_with(places=[figure.place("outputs.steps[0].low", 0, "x")]),
                unset_after_index,
                "Nested",
            )

        # Incompatible axis unit on a present indexed element is refused.
        with self.assertRaisesRegex(ValueError, "on an axis in A"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.samples[0]", 0, "x")], x_unit="A"
                ),
                nested,
                "Nested",
            )

        # Marker naming a member whose indexed list is shorter, or a missing
        # member, or omitting key, or disagreeing in coordinate, is refused.
        with self.assertRaisesRegex(ValueError, "out of 0"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.samples[0]", 0, "x")],
                    markers=[
                        figure.marker(0.5, 0.0, "m", "outputs.samples[0]", key="outb")
                    ],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "doesn't have"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.samples[0]", 0, "x")],
                    markers=[
                        figure.marker(0.5, 0.0, "m", "outputs.samples[0]", key="outz")
                    ],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(ValueError, "with no key"):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.samples[0]", 0, "x")],
                    markers=[figure.marker(0.5, 0.0, "m", "outputs.samples[0]")],
                ),
                nested,
                "Nested",
            )
        with self.assertRaisesRegex(
            ValueError, r"marks 'outputs\.samples\[0\]'\['outa'\] at 0\.9 V, not 0\.5 V"
        ):
            figure.check(
                panel_with(
                    places=[figure.place("outputs.samples[0]", 0, "x")],
                    markers=[
                        figure.marker(0.9, 0.0, "m", "outputs.samples[0]", key="outa")
                    ],
                ),
                nested,
                "Nested",
            )

    def test_named_repeated_message_keys_by_name_not_position(self) -> None:
        # A repeated message whose element carries a singular `string name`
        # field is keyed by `name` (as the spec language resolves `groups["0"]`
        # and keys `each`/`every`), not by decimal list position.
        nested = NestedResult(
            named_groups=[
                NamedGroup(
                    name="other",
                    level=Quantity(value=0.2, unit="V"),
                    samples=[Quantity(value=0.1, unit="V")],
                ),
                NamedGroup(
                    name="0",
                    level=Quantity(value=0.8, unit="V"),
                    samples=[Quantity(value=0.9, unit="V")],
                ),
            ],
            outputs={
                "outa": Span(
                    named_groups=[
                        NamedGroup(name="g0", level=Quantity(value=0.5, unit="V"))
                    ]
                )
            },
        )
        # Key "0" resolves to the element named "0" (0.8 V), and key "other"
        # resolves to the element named "other" (0.2 V), on markers and curves.
        shown = figure.figure(
            [
                figure.panel(
                    figure.axis("level", "V"),
                    figure.axis("sample", "V"),
                    [
                        figure.curve(
                            "other",
                            [0.0, 1.0],
                            [0.2, 0.2],
                            collection="named_groups",
                            key="other",
                        ),
                        figure.curve(
                            "0",
                            [0.0, 1.0],
                            [0.8, 0.8],
                            collection="named_groups",
                            key="0",
                        ),
                    ],
                    markers=[
                        figure.marker(
                            0.2, 0.1, "other", "named_groups.level", key="other"
                        ),
                        figure.marker(0.8, 0.9, "zero", "named_groups.level", key="0"),
                        figure.marker(
                            0.8, 0.9, "zero s0", "named_groups.samples[0]", key="0"
                        ),
                    ],
                )
            ],
            "Named repeated elements.",
            [
                figure.place("named_groups.level", 0, "x"),
                figure.place("named_groups.samples[0]", 0, "y"),
            ],
        )
        figure.check(shown, nested, "Nested")

        # Key "0" must NOT match position 0's value (0.2 V).
        with self.assertRaisesRegex(
            ValueError, r"marks 'named_groups\.level'\['0'\] at 0\.2 V, not 0\.8 V"
        ):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("level", "V"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.2, 0.0, "wrong", "named_groups.level", key="0"
                                )
                            ],
                        )
                    ],
                    "Wrong position.",
                    [figure.place("named_groups.level", 0, "x")],
                ),
                nested,
                "Nested",
            )

        # Missing name on marker or curve is refused.
        with self.assertRaisesRegex(ValueError, "doesn't have"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("level", "V"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.8, 0.0, "missing", "named_groups.level", key="1"
                                )
                            ],
                        )
                    ],
                    "Missing.",
                    [figure.place("named_groups.level", 0, "x")],
                ),
                nested,
                "Nested",
            )

        # Duplicate names for the requested key are refused.
        dup = NestedResult(
            named_groups=[
                NamedGroup(name="0", level=Quantity(value=0.2, unit="V")),
                NamedGroup(name="0", level=Quantity(value=0.8, unit="V")),
            ]
        )
        with self.assertRaisesRegex(ValueError, "matches 2 elements"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("level", "V"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.8, 0.0, "dup", "named_groups.level", key="0"
                                )
                            ],
                        )
                    ],
                    "Dup.",
                    [figure.place("named_groups.level", 0, "x")],
                ),
                dup,
                "Nested",
            )

        # Positional index `[0]` on a named list after a collection is refused
        # (named lists are selected by name, never by integer position).
        with self.assertRaisesRegex(ValueError, "named list"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("level", "V"),
                            figure.axis("y", "1"),
                            [],
                        )
                    ],
                    "Indexed named list.",
                    [figure.place("outputs.named_groups[0].level", 0, "x")],
                ),
                nested,
                "Nested",
            )

    def test_absent_indexed_element_through_unset_intermediate_message(self) -> None:
        # Place `outputs.steps[0].detail.samples[0]`: `outa` has the sample;
        # `outb` has `steps[0]` with `detail` unset. The place skips `outb`
        # because the indexed element is absent, while a marker naming `outb`
        # is still refused.
        nested = NestedResult(
            outputs={
                "outa": Span(
                    steps=[
                        Span(
                            detail=Span(
                                samples=[Quantity(value=0.25, unit="V")],
                            )
                        )
                    ]
                ),
                "outb": Span(steps=[Span()]),
            }
        )
        figure.check(
            figure.figure(
                [
                    figure.panel(
                        figure.axis("sample", "V"),
                        figure.axis("y", "1"),
                        [],
                        markers=[
                            figure.marker(
                                0.25,
                                0.0,
                                "outa",
                                "outputs.steps[0].detail.samples[0]",
                                key="outa",
                            )
                        ],
                    )
                ],
                "Skip absent indexed element.",
                [figure.place("outputs.steps[0].detail.samples[0]", 0, "x")],
            ),
            nested,
            "Nested",
        )
        with self.assertRaisesRegex(ValueError, "leaves unset"):
            figure.check(
                figure.figure(
                    [
                        figure.panel(
                            figure.axis("sample", "V"),
                            figure.axis("y", "1"),
                            [],
                            markers=[
                                figure.marker(
                                    0.25,
                                    0.0,
                                    "outb",
                                    "outputs.steps[0].detail.samples[0]",
                                    key="outb",
                                )
                            ],
                        )
                    ],
                    "Marker on absent element.",
                    [figure.place("outputs.steps[0].detail.samples[0]", 0, "x")],
                ),
                nested,
                "Nested",
            )


if __name__ == "__main__":
    unittest.main()
