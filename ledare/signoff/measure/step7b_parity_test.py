# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7b's temporary parity scaffold (proposals/measurement_api.md, step 7,
7b), which 7h removes: the crate `signoff_measure` held to the Python that
it is to replace (step7b_compare.py), on Ledare's own fixtures, on both
PDKs:

- operating_point_test.py's current mirror and stack, each alone and
  inside a block of its own, in their testbenches, a block of the bench
  beside the stack, and each block surrounded alone;
- the units' testbench of a MOSFET finger of either polarity at three
  currents, and the passive units of each resistor and capacitor class of
  the PDK's;
- the loaded inverter's spec of data, data_spec_test.py's, at every
  condition of its use, every DC state's and activity's testbench;
- channels.py's `channel_vector` on a corpus at random; and a metered
  transient that lacks a channel's vector;
- modified copies that the Python refuses, each refused alike, first: the
  loaded inverter's spec without its typical state, with two, and with an
  activity's period past its transient's stop; and a bench whose part's
  name isn't a part's, beside a net named as one inside the block;
- entering.py's `period` on a corpus at random, infinities and NaN among
  its values; and raw files, complex plots of signed zeros and infinities,
  and files that rawfile.py refuses.

Its required sets are derived apart from what it compares: each part's
comparisons are counted where both sides gave a value, and every kind of
comparison that the part makes must have been counted, the conditions'
number too, so that a refusal both sides share passes none."""

from __future__ import annotations

import dataclasses
import random
import struct
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inout
from ledare.signoff import channels, testing
from ledare.signoff.electromigration.testing import lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.measure import _step7b_parity as rust
from ledare.signoff.measure import step7b_compare as compare
from ledare.signoff.symmetry import operating_point
from ledare.spec import data_spec
from ledare.spec.conditions import nominal
from ledare.spec.data_spec import Files, spec_class
from ledare.spec.spec import activities

PDKS = ("gf180mcuD", "sky130A")


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _mirror(pdk: pdk_lib.Pdk) -> Block:
    """A 1 : 2 current mirror, the diode M1 on iin."""
    netlist = Netlist()
    core = pdk.device_class("core")
    netlist.add(
        "M1",
        core.nmos(w=units.um(2), l=units.um(1)),
        d="iin",
        g="iin",
        s="vss",
        b="vss",
    )
    netlist.add(
        "M2",
        core.nmos(w=units.um(2), l=units.um(1), multiplier=2),
        d="iout",
        g="iin",
        s="vss",
        b="vss",
    )
    return netlist.build("mirror", [inout("iin"), inout("iout"), ground("vss")])


def _stack(pdk: pdk_lib.Pdk) -> Block:
    """Two diode-connected NMOS in series, through a net of their own, mid."""
    netlist = Netlist()
    unit = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1))
    netlist.add("M1", unit, d="iin", g="iin", s="mid", b="vss")
    netlist.add("M2", unit, d="mid", g="mid", s="vss", b="vss")
    return netlist.build("stack", [inout("iin"), ground("vss")])


def _inside(block: Block, ports: list[str]) -> Block:
    """`block` inside a block of its own, as instance X1."""
    netlist = Netlist()
    netlist.place("X1", block, {p: p for p in ports})
    return netlist.build(
        "wrapped", [inout(p) for p in ports if p != "vss"] + [ground("vss")]
    )


def _fed(dut: Block, vdd: float) -> Block:
    """10 uA into the mirror's input, its output at half the supply."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, iin="iin", iout="iout", vss=GROUND)
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    netlist.add("IIN", parts.isource(10e-6), p="vdd", n="iin")
    netlist.add("VOUT", parts.vsource(vdd / 2), p="iout", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _pulsed(dut: Block, pdk: pdk_lib.Pdk, vdd: float, clash: bool) -> Block:
    """10 uA into the stack's input, which charges 5 fF there, beside
    another stack, a block of the bench; with `clash`, a net of the bench
    named as the one inside the block."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, iin="iin", vss=GROUND)
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    netlist.add("IIN", parts.isource(10e-6), p="vdd", n="iin")
    netlist.add("CIN", parts.capacitor(5e-15), a="iin", b=GROUND)
    netlist.add("LOAD", _stack(pdk), iin="other", vss=GROUND)
    netlist.add("IOTHER", parts.isource(5e-6), p="vdd", n="other")
    if clash:
        netlist.add("VCLASH", parts.vsource(0), p="DUT.X1.mid", n=GROUND)
    return netlist.build("pulsed", [ground(GROUND)])


def _units(pdk: pdk_lib.Pdk) -> list[circuit_pb2.Device]:
    """A unit of each resistor and capacitor class of the PDK's, of
    multiplier 1, as mirror.py's `unit_of` makes one."""
    found = []
    for classes, kind in (
        (pdk.descriptor.resistor_classes, "pdk_resistor"),
        (pdk.descriptor.capacitor_classes, "pdk_capacitor"),
    ):
        for c in classes:
            unit = circuit_pb2.Device(name="unit")
            message = getattr(unit, kind)
            message.cell = c.cell
            message.device_class = c.name
            message.width_nm = 2000
            message.length_nm = 4000
            message.multiplier = 1
            found.append(unit)
    return found


def _loaded_files(spec: Path | None = None) -> Files:
    """The loaded inverter's spec of data, of `spec` where given."""
    fixture = "_main/ledare/tests/data_spec_test"
    return Files(
        bench=_runfile(f"{fixture}/loaded.bench"),
        spec=spec or _runfile(f"{fixture}/loaded.spec"),
        descriptors=_runfile(f"{fixture}/loaded_descriptors.binpb"),
        types={
            "operating_point": _runfile(
                "_main/ledare/spec/measurements/library/operating_point_description.binpb"
            )
        },
        parameters_type="ledare.Length",
        requirements_type="ledare.electromigration.testing.Use",
    )


class TransformParityTest(unittest.TestCase):
    def test_the_crate_is_the_pythons_on_ledares_fixtures(self) -> None:
        rng = random.Random(7)
        count = compare.Count()
        for name in PDKS:
            pdk = pdk_lib.load(name)
            vdd = pdk.device_class("core").nominal_supply
            mirror = _mirror(pdk)
            nested = _inside(_stack(pdk), ["iin", "vss"])
            for dut, bench in (
                (mirror, _fed(mirror, vdd)),
                (_inside(mirror, ["iin", "iout", "vss"]), None),
                (nested, _pulsed(nested, pdk, vdd, clash=False)),
                (nested, _pulsed(nested, pdk, vdd, clash=True)),
            ):
                if bench is None:
                    bench = _fed(dut, vdd)
                compare.flat(self, count, dut)
                compare.transforms(self, count, bench, dut, rng)
                compare.transforms(self, count, compare.surrounded(dut), dut, rng)
            unit = mirror.module.netlist.devices[0].mosfet
            for polarity in (circuit_pb2.NMOS, circuit_pb2.PMOS):
                for amperes in (1e-6, -0.0, 2.5e-5):
                    given = circuit_pb2.Mosfet()
                    given.CopyFrom(unit)
                    given.polarity = polarity
                    compare.units(self, count, given, amperes)
            for passive in _units(pdk):
                compare.passives(self, count, passive, rng)
            # A device that has no units: refused alike.
            compare.passives(self, count, mirror.module.netlist.devices[0], rng)
        print(f"fixtures: {count.compared}")
        required = {
            "flat_devices",
            "current_probes",
            "held_devices",
            "metered",
            "read_currents",
            "read_voltages",
            "metered_currents",
            "metered_voltages",
            "period of currents",
            "period of voltages",
            "channels_of",
            "unit_bench",
            "passive_bench",
            "passive_analyses",
            "passive_values",
        }
        self.assertEqual(required - set(count.compared), set())

    def test_the_loaded_inverters_hooks_are_its_classs(self) -> None:
        rng = random.Random(11)
        count = compare.Count()
        files = _loaded_files()
        found = data_spec.bundled(files)
        conditions = 0
        for name in PDKS:
            pdk = pdk_lib.load(name)
            p = units.um(2)
            requirements = Use(lifetime=lifetime(90, (1.0, 1.1)))
            spec = spec_class(files)(
                testing.loaded(p, pdk), pdk, p, requirements=requirements
            )
            hooked = rust.Hooks(
                found.SerializeToString(deterministic=True),
                pdk.descriptor.SerializeToString(deterministic=True),
                spec.dut.package.SerializeToString(deterministic=True),
                p.SerializeToString(deterministic=True),
                requirements.SerializeToString(deterministic=True),
            )
            conditions += len(
                compare.hooks(self, count, hooked, spec, Tech(pdk), "//t", None, rng)
            )
        print(f"hooks: {conditions} conditions, {count.compared}")
        # Every corner with every passive corner, at two supplies, on each
        # PDK, which both PDKs' limits cover at 90 °C.
        self.assertEqual(conditions, 2 * 5 * 5 * 2)
        required = {
            "declared",
            "use_of",
            "conditions_of",
            "condition_proto",
            "dc_state",
            "activity",
            "held_devices",
            "metered",
            "channels_of",
        }
        self.assertEqual(required - set(count.compared), set())

    def test_a_channel_vector_of_a_corpus(self) -> None:
        rng = random.Random(3)
        count = compare.Count()
        parts_of = [
            "i(",
            "@m",
            ".",
            "x",
            "metered",
            "1",
            "10",
            "2",
            ".m0",
            "[id]",
            "[ibd]",
            ")",
            "[",
            "a",
        ]
        for _ in range(3000):
            names = [
                "".join(rng.choice(parts_of) for _ in range(rng.randint(1, 9)))
                for _ in range(rng.randint(0, 6))
            ]
            names += rng.sample(
                ["i(@m.xmetered1.m0[id])", "@mmetered1[id]", "i(@m.metered2.x[id])"],
                rng.randint(0, 2),
            )
            for k in (1, 2, 10):
                compare.same(
                    self,
                    count,
                    "channel_vector",
                    lambda names=names, k=k: channels.channel_vector(names, k),
                    lambda names=names, k=k: rust.channel_vector(names, k),
                )
        print(f"channel vectors: {count.compared}")
        self.assertGreater(count.compared["channel_vector"], 1000)

    def test_a_metered_transient_without_a_channel(self) -> None:
        count = compare.Count()
        pdk = pdk_lib.load("gf180mcuD")
        dut = _mirror(pdk)
        bench = _fed(dut, 3.3)
        found = compare.metered_result(dut, random.Random(5), 6, drop=1)
        compare.readers(
            self, count, bench, dut, None, found, (0.0, compare.result_of(found).x[-1])
        )
        # The channels are refused alike; the terminals are read.
        self.assertNotIn("channels_of", count.compared)
        self.assertIn("period of currents", count.compared)

    def test_what_the_python_refuses_is_refused_alike_and_first(self) -> None:
        count = compare.Count()
        pdk = pdk_lib.load("gf180mcuD")
        p = units.um(2)
        requirements = Use(lifetime=lifetime(90, (1.0,)))
        text = _loaded_files().spec.read_text()
        no_typical = text.replace("typical = True,", "", 1)
        two_typical = text.replace(
            'steered = "a",\n            doc = "A steered DC state."',
            "typical = True",
            1,
        )
        long = text.replace(
            'period = q("10 ns"),\n            steered',
            'period = q("30 ns"),\n            steered',
            1,
        )
        self.assertNotIn(text, (no_typical, two_typical, long))
        mirror = _mirror(pdk)
        with tempfile.TemporaryDirectory() as directory:
            # The last fails both ways at once, its parameters' message
            # unknown and no state typical: the message is refused first.
            for name, spec, parameters in (
                ("no_typical", no_typical, "ledare.Length"),
                ("two_typical", two_typical, "ledare.Length"),
                ("unknown_message", no_typical, "ledare.Nope"),
            ):
                path = Path(directory) / f"{name}.spec"
                path.write_text(spec)
                files = dataclasses.replace(
                    _loaded_files(path), parameters_type=parameters
                )
                found = data_spec.bundled(files).SerializeToString(deterministic=True)
                compare.same(
                    self,
                    count,
                    f"the class of {name}",
                    lambda files=files: spec_class(files),
                    lambda found=found: rust.Hooks(
                        found,
                        pdk.descriptor.SerializeToString(deterministic=True),
                        mirror.package.SerializeToString(deterministic=True),
                        b"",
                        b"",
                    ),
                    shape=lambda _: "made",
                    shaped=lambda _: "made",
                )
            unknown = compare.outcome(lambda: spec_class(files), crate=False)
            self.assertEqual(
                unknown,
                (
                    "error",
                    "ValueError: no message ledare.Nope is in the block's descriptors: a "
                    "spec of data's parameters and requirements are messages of the "
                    "block's protos",
                ),
            )
            path = Path(directory) / "long.spec"
            path.write_text(long)
            files = _loaded_files(path)
            spec = spec_class(files)(
                testing.loaded(p, pdk), pdk, p, requirements=requirements
            )
            hooked = rust.Hooks(
                data_spec.bundled(files).SerializeToString(deterministic=True),
                pdk.descriptor.SerializeToString(deterministic=True),
                spec.dut.package.SerializeToString(deterministic=True),
                p.SerializeToString(deterministic=True),
                requirements.SerializeToString(deterministic=True),
            )
            condition = next(iter(nominal.resolve(pdk)))
            for activity in activities(type(spec)):
                compare.same(
                    self,
                    count,
                    f"the activity {activity.name}",
                    lambda activity=activity: (
                        activity.activity(spec, condition).period_s
                    ),
                    lambda activity=activity: hooked.activity(
                        activity.name, compare._held(condition)
                    )[4],
                )
        # A bench's part whose name isn't a part's, beside a net named as
        # one inside the block: the part is refused first.
        nested = _inside(_stack(pdk), ["iin", "vss"])
        package = circuit_pb2.Package()
        package.CopyFrom(_pulsed(nested, pdk, 3.3, clash=True).package)
        (top,) = (m for m in package.modules if m.name == package.top)
        top.netlist.devices[0].name = "bad-name"
        bench = Block.of_package(package)
        compare.same(
            self,
            count,
            "metered",
            lambda: operating_point.metered(bench, nested),
            lambda: rust.metered(
                package.SerializeToString(deterministic=True),
                nested.package.SerializeToString(deterministic=True),
            ),
        )
        print(f"refusals: {count.compared}")
        # The activities whose periods the transient holds, alone.
        self.assertEqual(
            count.compared,
            {f"the activity {name}": 1 for name in ("cycling", "driven", "stepping")},
        )

    def test_a_period_corpus(self) -> None:
        count = compare.Count()
        compare.periods(self, count, random.Random(23), 4000)
        print(f"periods: {count.compared}")
        self.assertGreater(count.compared["period"], 300)
        self.assertGreater(count.compared["period of infinities or NaN"], 300)

    def test_raw_files(self) -> None:
        count = compare.Count()
        rng = random.Random(29)
        pool = [0.0, -0.0, float("inf"), float("-inf"), float("nan"), 1.0, 1e6]
        for _ in range(300):
            values = [
                complex(rng.choice(pool), rng.choice(pool))
                for _ in range(rng.randint(1, 5))
            ]
            compare.plots(
                self,
                count,
                compare.raw(
                    "AC Analysis", [("frequency", values), ("v(a)", values)], True
                ),
            )
        header = "Title: * t\nPlotname:  Op \nTitle: again\n"
        variables = "Variables:\n\t0\ttime\ttime\n"
        for broken in (
            header + "No. Variables: 1\n" + variables + "Binary:\n",
            header + "No. Variables: x\nNo. Points: 1\n" + variables + "Binary:\n",
            "No. Variables: 1\nNo. Points: 1\nVariables:\n\t0's\nBinary:\n",
            "No. Variables: 2\nNo. Points: 1\n" + variables + "Binary:\n",
            "No. Variables: 1\nNo. Points: 1\n" + variables + "Binary:\n",
            "No. Variables: 1\nNo. Points: 1\n" + variables,
            "Values:\n",
        ):
            compare.plots(self, count, broken.encode())
        whole = (
            "No. Variables: 1\nNo. Points: 1\nFlags: real\n" + variables + "Binary:\n"
        )
        compare.plots(self, count, whole.encode() + struct.pack("<d", -0.0))
        print(f"raw files: {count.compared}")
        self.assertGreater(count.compared["swept"], 250)


if __name__ == "__main__":
    unittest.main()
