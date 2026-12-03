# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the voltage check's program (voltages_report.rs) on its reports of
Ledare's own fixtures, which the build writes (voltages_fixtures.py), of
what Python that stays holds: of the use's highest supply against each
class, that every kind of device that the check holds has its classes held
(circuit/devices.py's `KINDS`) and that the cap on a test's supplies
(spec/conditions.py's `supply_cap`) is its figure; how an item names a
placed block's device (items.py's `device`); the report of a target of a
spec, of the inverter of Ledare's electromigration tests, with voltages made
up for it or simulated in process, and of Ledare's estimates; a proto3
double of -0.0 as upb writes it; and the program as a sweep runs it,
through voltages_program.py, of what reading the pool raises in process.
The junctions that a block's modules state forward-biased, and that the
crate's constants are Python's, are voltages_fixtures_test.rs's. A device's
quantities, the figures that hold them on both PDKs, the use's highest
supply against each class, `held`, each device's worst at the DC states and
over the periods, the nodes that put a quantity where it is, its time past
its figure, parts 1 to 3 at once, the report of a block without a spec or
without a device, and what the Python did that the crate does itself, on
plain data, are voltages_tests.rs's."""

from __future__ import annotations

import struct
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.pdk import (
    check_estimates,
    estimate_part_pb2,
    pdk_pb2,
    voltages_estimates_listing,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff import fixture_files, items, pool
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import (
    voltages_fixtures,
    voltages_program,
    voltages_report_pb2,
)
from ledare.sim.tolerances import TRANSIENT_RELTOL
from ledare.spec.conditions import SUPPLY_CLASS, Condition, supply_cap

GF180 = pdk_testing.load("gf180mcuD")
SKY130 = pdk_testing.load("sky130A")

# A MOSFET's quantities, one for each field of its polarity's voltage
# figures, which voltages_fixtures_test.rs holds the crate's to.
_MOSFET_QUANTITIES = 8


def _fixture_file(name: str) -> bytes:
    """The file `name` of the package's fixtures, which the build writes
    (voltages_fixtures.py)."""
    rlocation = own_path(f"ledare/signoff/voltages/fixtures/{name}")
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located).read_bytes()


def _report(fixture: str) -> voltages_report_pb2.VoltagesReport:
    """The report that the check's program wrote of `fixture`,
    "<case>_<pdk>", as its action runs it."""
    return voltages_report_pb2.VoltagesReport.FromString(
        _fixture_file(f"{fixture}.voltages_report.binpb")
    )


def _limits(pdk: pdk_lib.Pdk) -> pdk_pb2.VoltageFigures:
    return pdk.descriptor.signoff.voltages.limits


class SupplyTest(unittest.TestCase):
    """Part 1: the use's highest supply against each class of the block's
    devices, of what Python that stays holds."""

    def test_every_kind_that_the_check_holds_has_its_classes_held(self) -> None:
        """Each kind of device that the check holds, the PDK's, names a
        field of the voltage figures, by which part 1 holds its classes,
        and each field of classes' figures is a kind's, so that a new kind
        of the PDK's devices can't go unheld; a device of each reaches part
        1 (`kinds`, sky130A)."""
        descriptor = pdk_pb2.VoltageFigures.DESCRIPTOR
        assert descriptor is not None
        classes = {f.name for f in descriptor.fields if f.message_type is not None}
        devices = [k for k, facts in circuit_devices.KINDS.items() if not facts.ideal]
        fields = [circuit_devices.KINDS[k].voltage_figures for k in devices]
        self.assertNotIn(None, fields)
        self.assertEqual(set(fields), classes)
        found = _report("kinds_sky130A").supplies
        self.assertEqual(
            [f.device_class for f in found], ["core", "poly_high", "mim", "ndiode"]
        )

    def test_the_cap_on_a_tests_supplies_is_this_figure(self) -> None:
        """On each PDK, the cap on the supplies that a test states
        (`conditions.supply_cap`) is the figure to which this part holds a
        use's highest supply, of the core class's NMOS and PMOS alike: a
        use at the cap exactly is within it (`at_cap`)."""
        for pdk in (SKY130, GF180):
            with self.subTest(pdk=pdk.name):
                cap = supply_cap(pdk, SUPPLY_CLASS)
                assert cap is not None
                report = _report(f"at_cap_{pdk.name}")
                self.assertEqual(report.error, "")
                self.assertEqual(report.supply_v, cap.highest)
                (found,) = report.supplies
                self.assertEqual(found.limit_v, cap.highest)
                self.assertFalse(found.over)


class TerminalsTest(unittest.TestCase):
    """Part 2's items, of what Python that stays holds."""

    def test_a_placed_blocks_device_is_named_by_its_instances(self) -> None:
        """As the matching test names a placed block's group: the path of its
        instances, "/" between them, and ":" (items.py's `device`, which a
        finding of a placed block's device is named by in
        voltages_tests.rs)."""
        self.assertEqual(items.device((), "M3"), "M3")
        self.assertEqual(items.device(("X1",), "M3"), "X1:M3")
        self.assertEqual(items.device(("X1", "X3"), "M3"), "X1/X3:M3")


class MeasureTargetTest(unittest.TestCase):
    """A target's report, as its action writes it."""

    def test_a_dc_state_on_gf180mcuD(self) -> None:
        """Every condition of the electromigration check's pool, the highest
        supply 3.63 V, within its figures; the MOSFETs' figures, the
        junctions' unchecked."""
        report = _report("dc_state_gf180mcuD")
        self.assertEqual((report.error, report.unchecked), ("", ""))
        self.assertEqual(list(report.declared), ["the DC state midway"])
        self.assertEqual(report.no_activity, "the inverter held midway, biased at DC")
        self.assertEqual(report.kind, pdk_pb2.VoltageFigures.RELIABILITY)
        self.assertIn("GF180MCU design manual, 14.1", report.source)
        self.assertTrue(
            all(
                "6.2(c)" not in source for f in report.terminals for source in f.sources
            )
        )
        self.assertAlmostEqual(report.supply_v, 3.63)
        self.assertEqual(list(report.states), ["midway"])
        self.assertEqual(list(report.activities), [])
        self.assertEqual([f.item for f in report.supplies], ["core: supply"])
        self.assertEqual(len(report.terminals), 2 * _MOSFET_QUANTITIES)
        self.assertEqual(report.terminals[0].item, "MN: V_GS")
        self.assertFalse(any(f.over for f in [*report.supplies, *report.terminals]))
        gs = report.terminals[0]
        self.assertEqual(gs.condition, "tt, 125 °C, vdd 3.63 V")
        self.assertEqual(gs.kind, "nmos")
        self.assertIn("vdd 2.97, 3.3 and 3.63 V", report.conditions)

    def test_sky130A_at_1_1_of_its_supply(self) -> None:
        """Part 1 fails a use at 1.1 of 1.8 V, which part 2's states don't
        reach; the gate to body is unchecked."""
        report = _report("dc_state_sky130A")
        (core,) = report.supplies
        self.assertTrue(core.over)
        self.assertEqual(report.kind, pdk_pb2.VoltageFigures.MODEL_VALIDITY)
        over = [f.item for f in report.terminals if f.over]
        self.assertEqual(over, [])
        gb = next(f for f in report.terminals if f.item == "MN: V_GB")
        self.assertEqual(gb.unchecked, "SkyWater's ranges give none")

    def test_an_estimate_holds_each_device_and_part_1_the_pdks_figures(
        self,
    ) -> None:
        """Where the answers that the check reads are filled from one of
        Ledare's estimates, as sky130A's |V_GB| (`gate_body`): each device's
        quantity that the filled figure holds is held to it and names it,
        with its value beyond its tolerance, which no other finding keeps;
        the report names the estimate by each figure that it fills, with how
        many items it held; and the use's highest supply is held to the
        PDK's figures alone, as the cap of a test's supplies is."""
        report = _report("gate_body_sky130A")
        self.assertEqual(report.error, "")
        (supply,) = report.supplies
        self.assertEqual((supply.limit_v, supply.estimate), (1.95, ""))
        self.assertNotIn("V_GB", supply.bound)
        held = {f.item: f for f in report.terminals if f.estimate}
        self.assertEqual(sorted(held), ["MN: V_GB", "MP: V_GB"])
        for found in held.values():
            self.assertEqual(found.estimate, "estimated_gate_body_voltage")
            self.assertEqual((found.limit_v, found.unchecked), (0.5, ""))
            self.assertGreater(found.beyond_v, 0)
        self.assertTrue(any(f.over for f in held.values()))
        others = [f for f in [*report.supplies, *report.terminals] if not f.estimate]
        self.assertTrue(others)
        self.assertEqual({f.beyond_v for f in others}, {0.0})
        self.assertEqual(
            [(e.figure, e.field, e.held, e.firmness) for e in report.estimated],
            [
                ("core: nmos", "gate_body", 1, "Ledare's rough estimate"),
                ("core: pmos", "gate_body", 1, "Ledare's rough estimate"),
            ],
        )

    def test_gf180mcuDs_estimates_hold_the_devices_and_never_the_cap(
        self,
    ) -> None:
        """gf180mcuD's estimates of the junctions' forward bias and the poly
        resistors' voltage, loaded from their libraries as the check's
        program loads them (voltages_report.rs), the inverter's output 0.2 V
        above vdd, under the PMOS's n-well, in one DC state, and 0.2 V below
        ground, over the NMOS's substrate, in another (`estimates`): each
        device's forward bias is held to its class's and polarity's figure,
        the PMOS's 0.1 V falling short where the NMOS's 0.3 V holds the same
        0.2 V, its reverse bias unchecked still, and each poly resistor
        class's V_AB to 5 V; the use's highest supply names no estimate; and
        the descriptor that `pdk.load` reads answers both unchecked, though
        the estimates are in the runfiles. The cap on a test's supplies
        (`Conditions.resolve`) reads neither figure whatever the descriptor
        says, as `SUPPLY_BOUNDED` leaves out the forward bias and every
        passive's, and block code imports nothing of the estimates
        (estimates_imports_test), so no assertion of the cap here could
        fail."""
        report = _report("estimates_gf180mcuD")
        self.assertEqual(report.error, "")
        found = {f.item: f for f in report.terminals}
        pmos, nmos = found["MP: forward V_DB"], found["MN: forward V_DB"]
        self.assertAlmostEqual(pmos.volts, 0.2, delta=1e-6)
        self.assertAlmostEqual(nmos.volts, 0.2, delta=1e-6)
        self.assertEqual(
            (pmos.estimate, pmos.limit_v, pmos.over),
            ("estimated_forward_bias", 0.1, True),
        )
        self.assertEqual(
            (nmos.estimate, nmos.limit_v, nmos.over),
            ("estimated_forward_bias", 0.3, False),
        )
        reverse = found["MN: reverse V_DB"]
        self.assertEqual(reverse.estimate, "")
        self.assertIn("no figure for a junction's bias", reverse.unchecked)
        self.assertEqual(
            [(e.figure, e.field, e.held) for e in report.estimated],
            [
                ("core: nmos", "forward_bias", 2),
                ("core: pmos", "forward_bias", 2),
                ("thick_oxide: nmos", "forward_bias", 0),
                ("thick_oxide: pmos", "forward_bias", 0),
                ("poly_high", "across", 0),
                ("poly_p", "across", 0),
            ],
        )
        (supply,) = report.supplies
        self.assertEqual((supply.limit_v, supply.estimate), (3.63, ""))
        # Each poly resistor class's V_AB, its figure `across`, as the
        # estimates fill it.
        estimated = check_estimates.load(
            GF180, voltages_estimates_listing.ESTIMATES, estimate_part_pb2.EstimatePart
        )
        filled = check_estimates.filled(GF180.descriptor.signoff, estimated)
        for device_class in ("poly_high", "poly_p"):
            (held,) = [
                r.across
                for r in filled.answers.voltages.limits.resistors
                if r.device_class == device_class
            ]
            self.assertEqual(value_in(held.at_most, "V"), 5.0)
        descriptor = _limits(pdk_testing.load("gf180mcuD"))
        for mosfets in descriptor.mosfets:
            for polarity in (mosfets.nmos, mosfets.pmos):
                self.assertTrue(polarity.forward_bias.HasField("unchecked"))
        for resistors in descriptor.resistors:
            self.assertTrue(resistors.across.HasField("unchecked"))

    def test_an_activity_alone(self) -> None:
        """Part 1 and part 3: the activity's every time, its output kicked
        0.4 V above the rail, beyond the figures of both drains to their low
        gates and of the NMOS's drain to its source at the highest supply,
        which part 1 alone can't see; no DC state (`activity`)."""
        report = _report("activity_gf180mcuD")
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertEqual(list(report.states), [])
        self.assertEqual([f.item for f in report.supplies], ["core: supply"])
        self.assertEqual(list(report.terminals), [])
        self.assertEqual(len(report.transients), 2 * _MOSFET_QUANTITIES)
        over = {f.item: f for f in report.transients if f.over}
        self.assertEqual(sorted(over), ["MN: V_DS", "MN: V_GD", "MP: V_GD"])
        ds = over["MN: V_DS"]
        self.assertAlmostEqual(ds.volts, 3.63 + 0.4)
        self.assertEqual(
            (ds.state, ds.condition), ("cycling", "tt, 125 °C, vdd 3.63 V")
        )
        self.assertAlmostEqual(ds.time_s, 0.5e-9)
        # One node puts all three there: the output, 0.4 V above the
        # condition's supply.
        self.assertEqual(
            {tuple(c.node for c in f.causes) for f in over.values()}, {("y",)}
        )
        self.assertAlmostEqual(ds.causes[0].volts, 3.63 + 0.4)
        self.assertAlmostEqual(ds.causes[0].beyond_v, 0.4)
        # Over its figure over a period, it keeps its value beyond its
        # tolerance and its time past the figure, by which its test holds it
        # to a block's own figure for its class's transients; a finding
        # within its figure keeps neither, so that a block without one
        # writes the report that it wrote.
        self.assertAlmostEqual(ds.beyond_v, 4.03 - (TRANSIENT_RELTOL * 4.03 + 2e-6))
        self.assertEqual(
            (ds.past.state, ds.past.condition), ("cycling", "tt, 125 °C, vdd 3.63 V")
        )
        self.assertGreater(ds.past.fraction, 0)
        within = next(f for f in report.transients if not f.over)
        self.assertFalse(within.HasField("past"))
        self.assertEqual(within.beyond_v, 0.0)

    def test_a_block_without_a_device_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares: the check reads
        nothing of a block without a device of the inverter's spec, its
        readings without their pool's part, which its program would have
        asked for (`bare`), and reports no reason that it has nothing to
        read. A block without a spec too, and a descriptor that gives no
        figures, its error all the same, are voltages_tests.rs's."""
        report = _report("bare_gf180mcuD")
        self.assertEqual(
            (report.device_count, report.unchecked, report.error), (0, "", "")
        )
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))

    def test_a_class_without_figures_fails_before_the_pool_is_read(self) -> None:
        """A descriptor that answers with voltage figures, but none of the
        inverter's class (`classless`): the report says so, as part 1 finds
        it, before it records a DC state or reads the pool, whose own
        failure would hide it: its readings hold no pool's part, which its
        program would have asked for."""
        report = _report("classless_gf180mcuD")
        self.assertEqual(
            report.error,
            "the descriptor gives no voltage figures of class core (signoff.voltages)",
        )
        self.assertEqual(list(report.states), [])
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))

    def test_unchecked_and_what_keeps_it_from_measuring(self) -> None:
        """Unchecked as signoff/pool_measuring_test.py holds it, by the
        voltages' answer; what keeps the check from measuring is its error:
        a use without a lifetime (`lifeless`), and a descriptor that
        answers the hazard unchecked or not at all (`unanswered`,
        `unset`)."""
        report = _report("lifeless_gf180mcuD")
        self.assertIn("lifetime", report.error)
        self.assertEqual((list(report.supplies), list(report.terminals)), ([], []))
        unanswered = _report("unanswered_gf180mcuD")
        self.assertEqual(
            unanswered.unchecked, "gf180mcuD answers it unchecked: no figures"
        )
        unset = _report("unset_gf180mcuD")
        self.assertIn("signoff.voltages) is unanswered", unset.error)
        self.assertEqual(list(unset.supplies), [])

    def test_an_activity_simulated_in_process(self) -> None:
        """The inverter's input cycling, as the pool's benches simulate it,
        at two conditions (`activity_simulated`): its gates from rail to
        rail, its sources and bodies on the rails, every quantity measured
        over the period."""
        report = _report("activity_simulated_gf180mcuD")
        self.assertEqual(report.error, "")
        found = {f.item: f for f in report.transients}
        self.assertEqual(len(found), 2 * _MOSFET_QUANTITIES)
        self.assertAlmostEqual(found["MN: V_GS"].volts, 3.3, delta=1e-6)
        self.assertEqual(found["MN: V_GS"].condition, "tt, 125 °C, vdd 3.3 V")
        self.assertAlmostEqual(found["MP: reverse V_SB"].volts, 0, delta=1e-6)
        self.assertGreater(found["MN: V_DS"].volts, 3.3)

    def test_simulated_in_process(self) -> None:
        """The inverter at its input's half the supply, as the pool's benches
        simulate it, at two conditions (`simulated`): its gates at half the
        supply, its sources and bodies on the rails."""
        report = _report("simulated_gf180mcuD")
        found = {f.item: f for f in report.terminals}
        self.assertAlmostEqual(found["MN: V_GS"].volts, 3.3 / 2, delta=1e-6)
        self.assertAlmostEqual(found["MP: reverse V_SB"].volts, 0, delta=1e-6)
        self.assertEqual(found["MN: V_GS"].condition, "tt, 125 °C, vdd 3.3 V")


class MainTest(unittest.TestCase):
    """The action's program, given no pool, simulating the DC state itself
    (`action`)."""

    def test_the_report_of_the_inverter(self) -> None:
        report = _report("action_gf180mcuD")
        circuit = circuit_pb2.Package.FromString(
            _fixture_file("action_gf180mcuD.circuit.binpb")
        )
        self.assertEqual(
            (report.cell, report.pdk, report.error), (circuit.top, "gf180mcuD", "")
        )
        self.assertEqual(len(report.terminals), 2 * _MOSFET_QUANTITIES)
        self.assertEqual(report.terminals[0].condition, "tt, 125 °C, vdd 3.3 V")


class RustTest(unittest.TestCase):
    def test_a_negative_zero_as_upb_writes_it(self) -> None:
        """A proto3 double that is -0.0 is written, its bits not 0, as the
        crate's buffa writes it (voltages_tests.rs), and reads back."""
        found = voltages_report_pb2.VoltageFinding(volts=-0.0)
        written = found.SerializeToString()
        self.assertEqual(written, b"\x31" + struct.pack("<d", -0.0))
        read = voltages_report_pb2.VoltageFinding.FromString(written)
        self.assertEqual(struct.pack("<d", read.volts), struct.pack("<d", -0.0))


def _poolless() -> tuple[circuit_pb2.Package, PoolReadings]:
    """A block of an NMOS and its readings as a sweep builds them, of a DC
    state and an activity at one condition, with no reading yet."""
    package = circuit_pb2.Package(top="top")
    module = package.modules.add(name="top")
    module.netlist.devices.add(
        name="M0",
        mosfet=circuit_pb2.Mosfet(
            d="d", g="g", s="s", b="b", device_class="core", polarity=circuit_pb2.NMOS
        ),
    )
    condition = Condition(pdk=GF180, temperature_c=125)
    message = PoolReadings(spec=True, dut=package)
    message.declared.states.add(name="held")
    message.declared.activities.add(name="period")
    message.use.temperature_c = 125
    message.use.conditions.add(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )
    return package, message


class InProcessTest(unittest.TestCase):
    """The program as a sweep runs it, of readings built in process."""

    def test_a_refusal_in_process_reported(self) -> None:
        """What reading the pool raises in process that the check reports,
        an ElectromigrationError, is its report's error, with the DC states
        read recorded first; anything else is raised again."""
        package, message = _poolless()

        def given(readings: Readings) -> pool.Given:
            return pool.Given("//t:b", GF180, package, None, readings, None)

        # A part read in process that records the pool's error, which the
        # check reports, though it says that it read nothing: readings.py's
        # `_pool_part` holds a file's readings alone to that.
        returned = Readings(message, lambda: PoolReadings(error="returned refusal"))
        report = voltages_program.measure(given(returned))
        self.assertEqual(report.error, "returned refusal")
        self.assertEqual(list(report.states), ["held"])
        for error in (ElectromigrationError, ValueError):

            def raising(error: type[Exception] = error) -> PoolReadings:
                raise error("in-process refusal")

            read = Readings(message, raising)
            with self.subTest(error=error.__name__):
                if error is ValueError:
                    with self.assertRaisesRegex(ValueError, "^in-process refusal$"):
                        voltages_program.measure(given(read))
                    continue
                report = voltages_program.measure(given(read))
                self.assertEqual(report.error, "in-process refusal")
                self.assertEqual(list(report.states), ["held"])

    def test_each_poly_resistor_class_held_to_5_V(self) -> None:
        """gf180mcuD's poly resistors of each class, poly_high and poly_p,
        at rest: the program holds each one's V_AB to 5 V, Ledare's estimate
        of their voltage, as it fills the estimates in process, a figure of
        its own that no fixture's stimulus follows (commit a8089ebe8)."""
        package = circuit_pb2.Package(top="top")
        module = package.modules.add(name="top")
        for name, device_class in (("R1", "poly_high"), ("R2", "poly_p")):
            module.netlist.devices.add(
                name=name,
                pdk_resistor=circuit_pb2.PdkResistor(
                    a="a", b="b", body="vss", device_class=device_class
                ),
            )
        condition = Condition(pdk=GF180, temperature_c=125)
        message = PoolReadings(spec=True, dut=package)
        message.declared.states.add(name="held")
        message.declared.no_activity = "the resistors, held at DC"
        message.use.temperature_c = 125
        message.use.conditions.add(
            corner=condition.corner,
            passive_corner=condition.passive_corner,
            temperature_c=condition.temperature_c,
            supply_scale=condition.supply_scale,
            supply_class=condition.supply_class,
            vdd=condition.vdd,
            described=condition.describe(),
        )

        def part() -> PoolReadings:
            found = PoolReadings(read=True)
            held = found.voltages.add(state="held", condition=condition.describe())
            for name in ("R1", "R2"):
                held.held.devices.add(
                    name=name, terminals=("a", "b", "body"), values=(0.0, 0.0, 0.0)
                )
            return found

        report = voltages_program.measure(
            pool.Given("//t:b", GF180, package, None, Readings(message, part), None)
        )
        self.assertEqual(report.error, "")
        held = {f.item: f for f in report.terminals if f.item.endswith(": V_AB")}
        self.assertEqual(sorted(held), ["R1: V_AB", "R2: V_AB"])
        for finding in held.values():
            self.assertEqual(
                (finding.limit_v, finding.estimate),
                (5.0, "estimated_poly_resistor_voltage"),
            )


class FixturesTest(unittest.TestCase):
    """The command lines of the fixtures that the build writes
    (voltages_fixtures.py), which only a check that reads a deferred part would show:
    of a fixture whose readings defer the pool's part, the part told
    deferred to each program whose report the generator writes."""

    def test_the_deferred_fixtures_tell_the_pool_part(self) -> None:
        """The voltage check's fixtures whose readings defer the pool's
        part tell each program so, so that a check that read it would be
        refused where the fixture is written (commit a8089ebe8)."""
        for case in ("bare", "classless", "lifeless"):
            fixture = voltages_fixtures.CASES[case]("gf180mcuD")
            assert isinstance(fixture, fixture_files.PoolFixture)
            for hazard, program in voltages_fixtures.PROGRAMS.items():
                with self.subTest(case=case, hazard=hazard):
                    self.assertTrue(fixture.deferred)
                    arguments, _ = fixture_files.invocation(hazard, fixture, program)
                    self.assertIn("--pool-part=deferred", arguments)


if __name__ == "__main__":
    unittest.main()
