# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end planner-to-report test of per-device current attribution in the
symmetry test's drops on real Magic-extracted netlists and real PDK descriptors.

    parallel_resistor_drops_test <pdk>|<circuit>|<descriptor>|<extracted>|<extraction>|<readings>|<report> ...
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import extracted as extracted_lib
from ledare.layout import names
from ledare.pdk import testing as pdk_testing
from ledare.signoff.symmetry import (
    group_comparisons,
    symmetry_program,
    symmetry_readings_pb2,
    symmetry_report_pb2,
)
from ledare.toolbox.ngspice import simulation as simulation_lib

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _card_params(card: circuit_pb2.Cards.Card) -> dict[str, str]:
    return {p.name.lower(): p.value for p in card.device.parameters}


def _length_nm(raw: str, length_unit_m: float) -> int:
    return round(cards_lib.number(raw) * length_unit_m * 1e9)


def _solve_potentials(
    resistors: list[tuple[str, str, float]],
    reference: str,
    injected: dict[str, float],
) -> dict[str, float]:
    """Solves the grounded Laplacian of `resistors` with `reference` at 0 V."""
    nodes: list[str] = []
    seen: set[str] = set()
    for a, b, _ in resistors:
        for n in (a, b):
            if n not in seen:
                seen.add(n)
                nodes.append(n)
    for n in injected:
        if n not in seen:
            seen.add(n)
            nodes.append(n)
    unknowns = [n for n in nodes if n != reference]
    index = {n: i for i, n in enumerate(unknowns)}
    mat = np.zeros((len(unknowns), len(unknowns)), dtype=np.float64)
    rhs = np.zeros(len(unknowns), dtype=np.float64)
    for a, b, ohms in resistors:
        g = 1.0 / ohms
        if a in index:
            mat[index[a], index[a]] += g
        if b in index:
            mat[index[b], index[b]] += g
        if a in index and b in index:
            mat[index[a], index[b]] -= g
            mat[index[b], index[a]] -= g
    for node, amps in injected.items():
        if node in index:
            rhs[index[node]] += amps
    sol = np.linalg.solve(mat, rhs) if unknowns else np.zeros(0, dtype=np.float64)
    out = {reference: 0.0}
    for n, i in index.items():
        out[n] = float(sol[i])
    return out


def _strip_cards(
    readings: symmetry_readings_pb2.SymmetryReadings,
    removed_names: set[str],
) -> symmetry_readings_pb2.SymmetryReadings:
    """Returns a copy of `readings` with extracted SPICE cards in `removed_names` removed."""
    stripped = symmetry_readings_pb2.SymmetryReadings()
    stripped.CopyFrom(readings)
    kept = [
        item
        for item in stripped.netlist.body
        if not (
            item.HasField("card")
            and item.card.words
            and item.card.words[0] in removed_names
        )
    ]
    del stripped.netlist.body[:]
    stripped.netlist.body.extend(kept)
    return stripped


class ParallelResistorDropsTest(unittest.TestCase):
    def test_report_drops_follow_each_parallel_resistors_own_current(self) -> None:
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                _descriptor_loc,
                extraction_loc,
                readings_loc,
                report_loc,
                _cells_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name):
                pdk = pdk_testing.load(pdk_name)
                package = circuit_pb2.Package.FromString(
                    _runfile(circuit_loc).read_bytes()
                )
                extraction = extraction_pb2.Extraction.FromString(
                    _runfile(extraction_loc).read_bytes()
                )
                sizes = {
                    card.name: (card.device.size.width_nm, card.device.size.length_nm)
                    for card in extraction.cards
                    if card.WhichOneof("element") == "device"
                    and card.device.HasField("size")
                }
                readings = symmetry_readings_pb2.SymmetryReadings.FromString(
                    _runfile(readings_loc).read_bytes()
                )
                report = symmetry_report_pb2.SymmetryReport.FromString(
                    _runfile(report_loc).read_bytes()
                )

                self.assertTrue(readings.calibrated)
                self.assertTrue(readings.has_operating_point)

                # Parse the real Magic-extracted netlist and confirm XX1.R and XX2.R
                # are pooled as parallel devices on `(tail, vss, vss)` with the real
                # PDK resistor card spelling.
                parsed = extracted_lib.cards_of(extraction)
                extracted_cells = {
                    c.extracted_cell: c.cell
                    for c in pdk.descriptor.capacitor_classes
                    if c.extracted_cell
                }
                cards_by_name = {card.name: card for card in parsed.cards}
                flat_nets = names.flat_nets(package)
                res_spec = next(
                    r for r in pdk.descriptor.resistor_classes if r.name == "poly_high"
                )
                length_param = res_spec.spice.length.lower()
                width_param = res_spec.spice.width.lower()
                length_unit_m = simulation_lib.cards_of(pdk).length_unit_m

                parallel_cards: list[tuple[names.Device, int, str]] = []
                tail_terminals: list[tuple[str, str]] = []
                m1_tail_node: str | None = None
                m2_tail_node: str | None = None
                for dev, cands in names.matched(parsed, package, extracted_cells):
                    cand_names = sorted(c.name for c in cands)
                    for node, net in zip(dev.nodes, dev.nets, strict=True):
                        if net == "tail":
                            tail_terminals.append(("+".join(cand_names), node))
                    if cand_names == ["M1"]:
                        # MOSFET nodes: d, g, s, b -> s is index 2
                        m1_tail_node = dev.nodes[2]
                    elif cand_names == ["M2"]:
                        m2_tail_node = dev.nodes[2]
                    elif cand_names == ["XX1.R", "XX2.R"]:
                        self.assertEqual(dev.cell, res_spec.cell)
                        params = _card_params(cards_by_name[dev.name])
                        self.assertIn(length_param, params)
                        if width_param:
                            self.assertIn(width_param, params)
                        else:
                            self.assertNotIn("w", params)
                        l_nm = _length_nm(params[length_param], length_unit_m)
                        # The size that the extraction's typed result gives
                        # the card, which the report reads, is its text's.
                        w_nm = (
                            _length_nm(params[width_param], length_unit_m)
                            if width_param
                            else res_spec.fixed_width_nm
                        )
                        self.assertEqual(sizes[dev.name], (w_nm, l_nm))
                        # Find the card's node on `tail` (pin 0 or pin 1).
                        tail_nodes = [
                            node
                            for node, net in zip(
                                dev.nodes[:2], dev.nets[:2], strict=True
                            )
                            if net == "tail"
                        ]
                        self.assertEqual(len(tail_nodes), 1)
                        parallel_cards.append((dev, l_nm, tail_nodes[0]))

                self.assertEqual(len(parallel_cards), 2)
                self.assertEqual(
                    sorted(l_nm for _, l_nm, _ in parallel_cards),
                    [4000, 20000],
                )
                self.assertIsNotNone(m1_tail_node)
                self.assertIsNotNone(m2_tail_node)
                assert m1_tail_node is not None and m2_tail_node is not None

                # Read simulated operating-point currents from SymmetryReadings.
                currents: dict[str, dict[str, float]] = {
                    t.device: dict(zip(t.terminals, t.values, strict=True))
                    for t in readings.currents
                }
                i_short = currents["XX1.R"]["a"]
                i_long = currents["XX2.R"]["a"]
                i_m1_s = currents["M1"]["s"]
                i_m2_s = currents["M2"]["s"]
                self.assertGreater(abs(i_short), 3.0 * abs(i_long))

                # Extract the `tail` parasitic resistor network from the extracted netlist.
                tail_resistors: list[tuple[str, str, float]] = []
                for card in parsed.cards:
                    if card.HasField("resistor"):
                        a, b = card.resistor.nets
                        if names.net(a, flat_nets) == "tail":
                            tail_resistors.append(
                                (a, b, cards_lib.number(card.resistor.value))
                            )
                self.assertGreater(len(tail_resistors), 0)

                reference = tail_terminals[0][1]
                short_node = next(
                    node for _, l_nm, node in parallel_cards if l_nm == 4000
                )
                long_node = next(
                    node for _, l_nm, node in parallel_cards if l_nm == 20000
                )

                # Independent solve with per-device currents (what the fix computes).
                per_device_inj: dict[str, float] = {}
                for node, amps in (
                    (m1_tail_node, -i_m1_s),
                    (m2_tail_node, -i_m2_s),
                    (short_node, -i_short),
                    (long_node, -i_long),
                ):
                    per_device_inj[node] = per_device_inj.get(node, 0.0) + amps
                v_per_device = _solve_potentials(
                    tail_resistors, reference, per_device_inj
                )

                # Independent solve with the old equal split (what main did).
                equal_share = (i_short + i_long) / 2.0
                equal_inj: dict[str, float] = {}
                for node, amps in (
                    (m1_tail_node, -i_m1_s),
                    (m2_tail_node, -i_m2_s),
                    (short_node, -equal_share),
                    (long_node, -equal_share),
                ):
                    equal_inj[node] = equal_inj.get(node, 0.0) + amps
                v_equal = _solve_potentials(tail_resistors, reference, equal_inj)

                # Confirm the built SymmetryReport matches per-device attribution
                # and diverges cleanly from the old equal split.
                self.assertEqual(len(report.groups), 1)
                group = report.groups[0]
                self.assertEqual(group.group, "M1+M2")
                self.assertEqual(group.not_checked, "")
                (drops,) = [r for r in group.rules if r.rule == "wiring_drop_match"]
                self.assertEqual(drops.not_checked, "")
                self.assertTrue(drops.HasField("worst"))
                worst = drops.worst
                self.assertEqual(worst.net, "tail")
                self.assertEqual((worst.member, worst.other), ("M1", "M2"))

                self.assertAlmostEqual(
                    worst.value, v_per_device[m1_tail_node], delta=1e-11
                )
                self.assertAlmostEqual(
                    worst.other_value, v_per_device[m2_tail_node], delta=1e-11
                )

                reported_delta = abs(worst.value - worst.other_value)
                equal_delta = abs(v_equal[m1_tail_node] - v_equal[m2_tail_node])
                self.assertGreater(reported_delta, 10e-6)
                self.assertGreater(reported_delta, 3.0 * equal_delta)

        self.assertEqual(sorted(seen), sorted(_PDKS))

    def test_missing_parallel_resistor_cards_are_refused(self) -> None:
        symmetry_report = _runfile(os.environ["SYMMETRY_REPORT"])
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                descriptor_loc,
                extraction_loc,
                readings_loc,
                _report_loc,
                _cells_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name):
                pdk = pdk_testing.load(pdk_name)
                circuit_path = _runfile(circuit_loc)
                descriptor_path = _runfile(descriptor_loc)
                package = circuit_pb2.Package.FromString(circuit_path.read_bytes())
                readings = symmetry_readings_pb2.SymmetryReadings.FromString(
                    _runfile(readings_loc).read_bytes()
                )
                parsed = extracted_lib.cards_of(
                    extraction_pb2.Extraction.FromString(
                        _runfile(extraction_loc).read_bytes()
                    )
                )
                extracted_cells = {
                    c.extracted_cell: c.cell
                    for c in pdk.descriptor.capacitor_classes
                    if c.extracted_cell
                }
                resistor_cards = [
                    dev.name
                    for dev, cands in names.matched(parsed, package, extracted_cells)
                    if sorted(c.name for c in cands) == ["XX1.R", "XX2.R"]
                ]
                self.assertEqual(len(resistor_cards), 2)

                # The extraction's typed result, whose passives' sizes the
                # report's action gives it.
                extraction_path = _runfile(extraction_loc)
                with tempfile.TemporaryDirectory() as tmp:
                    tmp_path = Path(tmp)
                    # Removing one card from the parallel group must refuse via MirrorError.
                    one_missing = _strip_cards(readings, {resistor_cards[0]})
                    one_path = tmp_path / "one_missing.binpb"
                    one_path.write_bytes(one_missing.SerializeToString())
                    res_one = subprocess.run(
                        [
                            str(symmetry_report),
                            "report",
                            f"--circuit={circuit_path}",
                            f"--pdk={pdk_name}",
                            f"--descriptor={descriptor_path}",
                            f"--extraction={extraction_path}",
                            f"--readings={one_path}",
                            f"--report={tmp_path / 'one_report.binpb'}",
                        ],
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    self.assertEqual(res_one.returncode, 1, res_one.stderr)
                    self.assertIn(
                        "ledare.signoff.symmetry.mirror.MirrorError:",
                        res_one.stderr,
                    )
                    self.assertIn("tail: cannot attribute XX1.R+XX2.R:", res_one.stderr)
                    self.assertIn("0 in the extracted netlist", res_one.stderr)

                    # Removing both cards from the parallel group must also refuse via MirrorError.
                    both_missing = _strip_cards(readings, set(resistor_cards))
                    both_path = tmp_path / "both_missing.binpb"
                    both_path.write_bytes(both_missing.SerializeToString())
                    res_both = subprocess.run(
                        [
                            str(symmetry_report),
                            "report",
                            f"--circuit={circuit_path}",
                            f"--pdk={pdk_name}",
                            f"--descriptor={descriptor_path}",
                            f"--extraction={extraction_path}",
                            f"--readings={both_path}",
                            f"--report={tmp_path / 'both_report.binpb'}",
                        ],
                        capture_output=True,
                        text=True,
                        check=False,
                    )
                    self.assertEqual(res_both.returncode, 1, res_both.stderr)
                    self.assertIn(
                        "ledare.signoff.symmetry.mirror.MirrorError: "
                        "tail: cannot attribute XX1.R+XX2.R: "
                        "XX1.R, XX2.R have 2 units in the schematic, "
                        "but 0 in the extracted netlist",
                        res_both.stderr,
                    )

        self.assertEqual(sorted(seen), sorted(_PDKS))

    def test_the_programs_in_process_read_the_typed_results_sizes(self) -> None:
        """symmetry_program.py's `report_of` and group_comparisons.py's
        `groups_of`, of the built readings, the extraction's typed result
        and the layout's cells, give the action's report, and each
        comparison of its groups, as `report_of` does without the cells;
        without the typed result, the parallel resistors' drops are
        refused."""
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                _descriptor_loc,
                extraction_loc,
                readings_loc,
                report_loc,
                cells_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name):
                pdk = pdk_testing.load(pdk_name)
                circuit = _runfile(circuit_loc)
                readings = _runfile(readings_loc)
                extraction = _runfile(extraction_loc)
                cells = _runfile(cells_loc)
                built = symmetry_report_pb2.SymmetryReport.FromString(
                    _runfile(report_loc).read_bytes()
                )
                self.assertEqual(
                    symmetry_program.report_of(
                        pdk, circuit, readings, extraction, cells
                    ),
                    built,
                )
                # The layout's cells change no comparison that the report
                # made before it read them.
                self.assertEqual(
                    symmetry_program.report_of(pdk, circuit, readings, extraction),
                    built,
                )
                found = group_comparisons.groups_of(
                    pdk, circuit, readings, extraction, cells
                )
                self.assertEqual(
                    [group.group for group in found],
                    [group.group for group in built.groups],
                )
                self.assertTrue(
                    any(rule.comparisons for group in found for rule in group.rules)
                )
                with self.assertRaisesRegex(
                    Exception,
                    "cannot attribute XX1.R\\+XX2.R: extracted card .* has no size "
                    "in the extraction's typed result",
                ):
                    symmetry_program.report_of(pdk, circuit, readings)
        self.assertEqual(sorted(seen), sorted(_PDKS))

    def test_parallel_resistors_without_their_typed_sizes_are_refused(
        self,
    ) -> None:
        """Without the extraction's typed result, as of readings of a
        netlist of text, the parallel resistors have no sizes to tell them
        apart by, and both programs refuse their drops, where #178 refused a
        command line without the simulator's configuration."""
        symmetry_report = _runfile(os.environ["SYMMETRY_REPORT"])
        group_lines = _runfile(os.environ["GROUP_LINES"])
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                descriptor_loc,
                _extraction_loc,
                readings_loc,
                _report_loc,
                _cells_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name), tempfile.TemporaryDirectory() as tmp:
                circuit_path = _runfile(circuit_loc)
                descriptor_path = _runfile(descriptor_loc)
                readings_path = _runfile(readings_loc)
                out_path = Path(tmp) / "report.binpb"
                refused = "tail: cannot attribute XX1.R+XX2.R: extracted card "
                unsized = "has no size in the extraction's typed result"

                res_report = subprocess.run(
                    [
                        str(symmetry_report),
                        "report",
                        f"--circuit={circuit_path}",
                        f"--pdk={pdk_name}",
                        f"--descriptor={descriptor_path}",
                        f"--readings={readings_path}",
                        f"--report={out_path}",
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res_report.returncode, 1, res_report.stderr)
                self.assertIn(
                    "ledare.signoff.symmetry.mirror.MirrorError: " + refused,
                    res_report.stderr,
                )
                self.assertIn(unsized, res_report.stderr)

                res_lines = subprocess.run(
                    [
                        str(group_lines),
                        str(readings_path),
                        str(circuit_path),
                        f"--descriptor={descriptor_path}",
                    ],
                    capture_output=True,
                    text=True,
                    check=True,
                )
                (error,) = [
                    line
                    for line in res_lines.stdout.splitlines()
                    if line.startswith("ERR ")
                ]
                _, class_name, words = error.split(" ")
                self.assertEqual(
                    class_name, "ledare.signoff.symmetry.mirror.MirrorError"
                )
                said = bytes.fromhex(words).decode()
                self.assertIn(refused, said)
                self.assertIn(unsized, said)

        self.assertEqual(sorted(seen), sorted(_PDKS))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
