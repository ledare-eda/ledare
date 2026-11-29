# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every deck's capture of its operating point (simulator.py, `_deck`;
docs/simulations.md, "What every simulation keeps of its operating
point"): once a seed, after its analyses, the nets inside the testbench's
instances, its devices' quantities, and of a noise analysis each device's
contribution to its totals, leaving every other output as it was, to the
byte, on both PDKs.

What the tests read the outputs with is the tests' own (`_listed`), as no
reader of Ledare's reads them yet."""

from __future__ import annotations

import math
import re
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    ground,
    inp,
    out,
)
from ledare.sim import kernel, netlister, rawfile, session_pb2, simulator
from ledare.sim.simulator import (
    Ac,
    Analysis,
    Dc,
    Noise,
    Op,
    Tran,
    _ngspice,
    _Simulator,
)

_PDKS = ("sky130A", "gf180mcuD")
# The quantities that each MOSFET's entry of a listing has.
_MOSFET = ("id", "vgs", "vds", "vbs", "vth", "vdsat", "gm", "gds", "gmbs")
_MOSFET += ("cgg", "cgs", "cgd")
# The last line of a capture's own, which unsets its variables.
_UNSET = "unset ledare_status ledare_point ledare_listed"
# The names of the capture's outputs.
_CAPTURED = re.compile(r"^(m\d+_)?\d+_(op\.raw|devices\.show|\d+_noise\.raw)$")


@schematic_script
def inverter(p: NoParameters, pdk: Pdk) -> str:
    """An inverter whose pull-down is two NMOS in series, so that it has a
    net of its own, `n1`."""
    del p
    core = pdk.device_class("core")
    w = 4 * core.min_width_nm
    length = core.min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {w}, l = {length})
        nmos("MN1", "core", d = "y", g = "a", s = "n1", b = "vss", w = {w}, l = {length})
        nmos("MN2", "core", d = "n1", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
    """


buffer = schematic_script(
    "buffer",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stage"), a = "a", y = "mid", vdd = "vdd", vss = "vss")
    instance("X2", child("stage"), a = "mid", y = "y", vdd = "vdd", vss = "vss")
    """,
    children={"stage": inverter},
    module=__name__,
)


def _bench(
    pdk: Pdk, vin_fraction: float = 0.45, pulsed_from: float | None = None
) -> Block:
    """The buffer, driven near its threshold so that its MOSFETs conduct,
    into a load of 10 kOhm; with `pulsed_from`, its input a pulse from that
    fraction of the supply, and its supply a pulse from 1.1 times it, each
    other than its DC value."""
    vdd = pdk.device_class("core").nominal_supply
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "DUT", buffer(NoParameters(), pdk), a="in", y="out", vdd="vdd", vss=GROUND
    )
    pulse = None if pulsed_from is None else parts.pulse(1.1 * vdd, vdd, delay_s=1e-9)
    netlist.add("VDD", parts.vsource(vdd, transient=pulse), p="vdd", n=GROUND)
    drive = (
        None
        if pulsed_from is None
        else parts.pulse(pulsed_from * vdd, vin_fraction * vdd, delay_s=1e-9)
    )
    netlist.add(
        "VIN",
        parts.vsource(vin_fraction * vdd, ac=1.0, transient=drive),
        p="in",
        n=GROUND,
    )
    netlist.add("RL", parts.resistor(1e4), a="out", b=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _run(
    request: session_pb2.SessionRequest, pdk: Pdk | None, mismatch: bool = False
) -> dict[str, bytes]:
    ngspice, environment = _ngspice()
    if pdk is None:
        root = Path(".")
    else:
        root = pdk_lib.mismatch_root(pdk) if mismatch else pdk_lib.models_root(pdk)
    result = kernel.execute(request, root, ngspice, environment, timeout=300)
    return {wave.name: wave.raw for wave in result.waveforms}


def _without_capture(
    request: session_pb2.SessionRequest,
) -> session_pb2.SessionRequest:
    """`request` as the deck was before the capture: without each seed's
    capture (from its `destroy all` to its `unset` of its variables, and the
    restore of the save list after it), the noise analyses' points per
    summary, the saves of each device's noise and the writes of the totals,
    and the outputs of all of them."""
    lines = request.deck.split("\n")
    kept: list[str] = []
    skip = 0
    for line in lines:
        if skip:
            skip -= 1
            continue
        if line.startswith("save onoise_total"):
            continue
        if line == "setplot next":
            skip = 1
            continue
        if line.startswith("noise "):
            line = line.removesuffix(" 1")
        kept.append(line)
    while _UNSET in kept:
        end = kept.index(_UNSET)
        start = max(i for i in range(end) if kept[i] == "destroy all")
        self_check = "\n".join(kept[start:end])
        assert "_op.raw" in self_check, self_check
        del kept[start : end + 1]
        if kept[start] == "delete all":
            del kept[start]
            while kept[start].startswith("save "):
                del kept[start]
    return session_pb2.SessionRequest(
        deck="\n".join(kept),
        spiceinit=request.spiceinit,
        outputs=[o for o in request.outputs if not _CAPTURED.match(o.name)],
    )


def _listed(text: str) -> dict[str, dict[str, float]]:
    """The devices of a `<seed>_devices.show` listing, by their names, each
    with its quantities: blocks of a device kind's header, a row of up to
    three devices' names, of their models (where the kind has models) and
    of each quantity, and an empty line. A quantity that the kind lacks,
    `?????????`, is left out."""
    found: dict[str, dict[str, float]] = {}
    names: list[str] = []
    for line in text.split("\n"):
        words = line.split()
        if not words or line.startswith(" ") and not line.startswith("  "):
            names = []
            continue
        if words[0] == "device":
            names = words[1:]
            for name in names:
                found[name] = {}
        elif words[0] != "model":
            for name, value in zip(names, words[1:], strict=True):
                if not value.startswith("?"):
                    found[name][words[0]] = float(value)
    return found


def _scalars(raw: bytes) -> dict[str, float]:
    (plot,) = rawfile.read(raw)
    return {name: float(np.real(v[0])) for name, v in plot.vectors.items()}


class CaptureTest(unittest.TestCase):
    def test_the_capture_leaves_every_other_output_as_it_was(self) -> None:
        """Each analysis's plot, and each read-back of the stress, is the
        same, to the byte, as that of the deck without the capture: of
        operating points and AC analyses, which a session may share, of a DC
        sweep, a transient and a noise analysis, and of Monte Carlo samples
        that deal mismatch, on both PDKs."""
        cases: Sequence[tuple[str, Sequence[Analysis], bool]] = (
            ("op and ac", (Op(), Ac(1e3, 1e9, 5), Op(sources={"VIN": 0.1})), False),
            ("dc", (Dc("VIN", 0.0, 1.0, 0.05),), False),
            ("tran", (Tran(1e-10, 2e-9),), False),
            ("tran from other values", (Tran(1e-10, 2e-9),), False),
            ("noise", (Op(), Noise("out", "VIN", 1e3, 1e9, 5)), False),
            ("samples", (Op(), Ac(1e3, 1e9, 5)), True),
        )
        for name in _PDKS:
            pdk = pdk_lib.load(name)
            mismatch = tuple(
                (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
            )
            for case, analyses, samples in cases:
                bench = _bench(pdk, pulsed_from=0.8 if "other" in case else None)
                with self.subTest(pdk=name, case=case):
                    simulator = (
                        _Simulator(
                            pdk,
                            params=mismatch,
                            seed=1,
                            session_seeds=(1, 2),
                            mismatch=True,
                        )
                        if samples
                        else _Simulator(pdk)
                    )
                    request = simulator.request(bench, analyses)
                    before = _without_capture(request)
                    self.assertNotIn("_op.raw", before.deck)
                    captured = _run(request, pdk, samples)
                    alone = _run(before, pdk, samples)
                    self.assertTrue(alone)
                    for output, raw in alone.items():
                        self.assertEqual(captured[output], raw, output)
                    self.assertEqual(
                        sorted(set(captured) - set(alone)),
                        sorted(
                            o.name for o in request.outputs if _CAPTURED.match(o.name)
                        ),
                    )

    def test_a_capture_that_fails_keeps_the_analyses_and_says_so(self) -> None:
        """A DC sweep that converges, of a source whose own DC value no
        solve of ngspice's reaches, 1e300 V: the capture's `op` fails, and
        the session doesn't, its sweep the same to the byte as without the
        capture, its operating point the marker of none, on both PDKs."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                vdd = pdk.device_class("core").nominal_supply
                bench = _bench(pdk, vin_fraction=1e300 / vdd)
                request = _Simulator(pdk).request(
                    bench, [Dc("VIN", 0.0, vdd, vdd / 10)]
                )
                outputs = _run(request, pdk)
                alone = _run(_without_capture(request), pdk)
                self.assertEqual(outputs["0_0.raw"], alone["0_0.raw"])
                (sweep,) = rawfile.read(alone["0_0.raw"])
                self.assertEqual(len(sweep.vectors[sweep.variables[0]]), 11)
                (point,) = rawfile.read(outputs["0_op.raw"])
                self.assertEqual(point.name, "Operating Point")
                self.assertEqual(list(point.vectors), ["no_operating_point"])
                self.assertEqual(float(point.vectors["no_operating_point"][0]), 1.0)
                self.assertEqual(outputs["0_devices.show"], b"no operating point\n")

    def test_the_operating_point_is_every_sources_dc_value(self) -> None:
        """After a transient whose sources start other than at their DC
        values, the capture is of the circuit at its sources' DC values,
        not the transient's start."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                vdd = pdk.device_class("core").nominal_supply
                bench = _bench(pdk, pulsed_from=0.8)
                outputs = _run(_Simulator(pdk).request(bench, [Tran(1e-10, 2e-9)]), pdk)
                point = _scalars(outputs["0_op.raw"])
                self.assertAlmostEqual(point["v(in)"], 0.45 * vdd, places=12)
                self.assertAlmostEqual(point["v(vdd)"], vdd, places=12)
                (transient,) = rawfile.read(outputs["0_0.raw"])
                self.assertAlmostEqual(
                    float(np.real(transient.vectors["v(in)"][0])), 0.8 * vdd, places=9
                )
                self.assertAlmostEqual(
                    float(np.real(transient.vectors["v(vdd)"][0])), 1.1 * vdd, places=9
                )

    def test_a_name_too_long_to_save_is_left_out(self) -> None:
        """A net whose saved name is the longest that the capture saves, 500
        characters, is in it; one of 600, on which ngspice would abort, is
        left out, and the analyses run as without it."""
        longest = "n" * (500 - len("v(xDUT.)"))
        longer = "m" * 600
        chain = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        chain.add("R1", parts.resistor(1e3), a="a", b=longest)
        chain.add("R2", parts.resistor(1e3), a=longest, b=longer)
        chain.add("R3", parts.resistor(1e3), a=longer, b="y")
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(1.0, ac=1.0), p="in", n="gnd")
        netlist.add("DUT", chain.build("chain", [inp("a"), out("y")]), a="in", y="out")
        netlist.add("RL", parts.resistor(1e3), a="out", b="gnd")
        bench = netlist.build("bench", [ground("gnd")])
        request = _Simulator(None).request(bench, [Op()])
        self.assertEqual(len(f"v(xDUT.{longest})"), 500)
        self.assertIn(f"save v(xDUT.{longest})\n", request.deck)
        self.assertNotIn(f"v(xDUT.{longer})", request.deck)
        outputs = _run(request, None)
        point = _scalars(outputs["0_op.raw"])
        self.assertAlmostEqual(point[f"v(xdut.{longest})"], 0.75, places=9)
        self.assertEqual(
            _run(_without_capture(request), None)["0_0.raw"], outputs["0_0.raw"]
        )

    def test_a_listings_voltages_are_bsim4s(self) -> None:
        """A MOSFET's vgs, vds and vbs are its netlist's terminals'
        differences, gate, drain and bulk less source, times its type, an
        NMOS's as they are and a PMOS's negated, as BSIM4 gives them, so that
        a PMOS whose drain is above its source has a negative vds; its id,
        gm, vth and vdsat are of its channel in the mode that BSIM4 solves
        it in, which takes the higher terminal as the drain where vds is
        negative: that PMOS's are those of the same PMOS turned round, its id
        positive, as every device's here."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                core = pdk.device_class("core")
                vdd = core.nominal_supply
                size = {"w": 4 * core.min_width_nm, "l": core.min_length_nm}
                netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                for node, value in (("hi", vdd), ("lo", 0.3 * vdd), ("g", 0.0)):
                    netlist.add(f"V{node}", parts.vsource(value), p=node, n=GROUND)
                netlist.add("VGN", parts.vsource(vdd), p="gn", n=GROUND)
                devices = {
                    "MN": (core.nmos(**size), "hi", "gn", "lo", GROUND, 1),
                    "MP": (core.pmos(**size), "lo", "g", "hi", "hi", -1),
                    # MP turned round: its drain above its source.
                    "MR": (core.pmos(**size), "hi", "g", "lo", "hi", -1),
                }
                for device, (part, d, g, s, b, _) in devices.items():
                    netlist.add(device, part, d=d, g=g, s=s, b=b)
                bench = netlist.build("signs", [ground(GROUND)])
                outputs = _run(_Simulator(pdk).request(bench, [Op()]), pdk)
                listed = _listed(outputs["0_devices.show"].decode())
                point = _scalars(outputs["0_op.raw"])

                def v(net: str) -> float:
                    return 0.0 if net == GROUND else point[f"v({net})"]

                found = {}
                for device, (_, d, g, s, b, sign) in devices.items():
                    (found[device],) = [
                        q for n, q in listed.items() if f".x{device.lower()}." in n
                    ]
                    quantities = found[device]
                    self.assertAlmostEqual(
                        quantities["vds"], sign * (v(d) - v(s)), places=9
                    )
                    self.assertAlmostEqual(
                        quantities["vgs"], sign * (v(g) - v(s)), places=9
                    )
                    # BSIM4's bulk, solved to its own tolerance.
                    self.assertAlmostEqual(
                        quantities["vbs"], sign * (v(b) - v(s)), places=6
                    )
                    self.assertGreater(quantities["id"], 0)
                    self.assertGreater(quantities["vth"], 0)
                self.assertLess(found["MR"]["vds"], 0)
                for quantity in ("id", "gm", "gds", "vth", "vdsat"):
                    self.assertEqual(found["MR"][quantity], found["MP"][quantity])

    def test_the_operating_point_has_the_nets_inside_every_instance(self) -> None:
        """`<seed>_op.raw` has what every analysis saves and the nets inside
        the testbench's instances at every level, but their ports, at the
        operating point that a probe of them reads."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                bench = _bench(pdk)
                simulator = _Simulator(pdk)
                outputs = _run(simulator.request(bench, [Ac(1e3, 1e6, 2)]), pdk)
                point = _scalars(outputs["0_op.raw"])
                inner = ["v(xdut.mid)", "v(xdut.xx1.n1)", "v(xdut.xx2.n1)"]
                self.assertEqual(
                    sorted(point),
                    sorted(["i(vvdd)", "i(vvin)", "v(in)", "v(out)", "v(vdd)", *inner]),
                )
                probes = ["DUT.mid", "DUT.X1.n1", "DUT.X2.n1"]
                probed = simulator.op(bench, probes)
                for vector, probe in zip(inner, probes, strict=True):
                    *inside, net = probe.split(".")
                    self.assertAlmostEqual(
                        point[vector], probed.scalar_v(net, inside), places=9
                    )

    def test_each_device_is_listed_with_its_quantities(self) -> None:
        """`<seed>_devices.show` lists every MOSFET, by the name that ngspice
        gives it and the netlister writes, with its quantities, and every
        voltage source with its current."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                bench = _bench(pdk)
                outputs = _run(_Simulator(pdk).request(bench, [Op()]), pdk)
                listed = _listed(outputs["0_devices.show"].decode())
                devices: list[str] = []
                netlister.circuit(
                    bench.package,
                    pdk.descriptor,
                    devices=devices,
                    cell_devices=simulator.cell_devices(pdk),
                )
                mosfets = [d for d in devices if d.startswith("m.")]
                self.assertEqual(len(mosfets), 6)
                self.assertEqual(sorted(d for d in listed if d[0] == "m"), mosfets)
                for mosfet in mosfets:
                    self.assertEqual(sorted(listed[mosfet]), sorted(_MOSFET))
                    self.assertTrue(
                        all(math.isfinite(v) for v in listed[mosfet].values())
                    )
                # Each conducts: the input is near the threshold.
                self.assertTrue(all(listed[m]["id"] != 0 for m in mosfets))
                point = _scalars(outputs["0_op.raw"])
                for source in ("vvdd", "vvin"):
                    self.assertEqual(listed[source]["i"], point[f"i({source})"])

    def test_a_noise_analysis_keeps_each_devices_contribution(self) -> None:
        """The totals of a noise analysis, `<seed>_<index>_noise.raw`, have
        each device's contribution to the output noise, a MOSFET's with its
        channel's thermal and its flicker noise, which add up, as powers, to
        the total."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                bench = _bench(pdk)
                request = _Simulator(pdk).request(
                    bench, [Noise("out", "VIN", 1e3, 1e9, 5)]
                )
                # As ngspice writes a plot of voltages, `v(onoise_total)`.
                totals = {
                    vector.removeprefix("v(").removesuffix(")"): value
                    for vector, value in _scalars(
                        _run(request, pdk)["0_0_noise.raw"]
                    ).items()
                }
                devices: list[str] = []
                netlister.circuit(
                    bench.package,
                    pdk.descriptor,
                    devices=devices,
                    cell_devices=simulator.cell_devices(pdk),
                )
                contributions = {
                    vector: value
                    for vector, value in totals.items()
                    if vector.startswith(("onoise_total.", "onoise_total_"))
                }
                mosfets = [d for d in devices if d[0] == "m"]
                self.assertIn("inoise_total", totals)
                self.assertEqual(
                    sorted(contributions),
                    sorted(
                        [
                            *(
                                f"onoise_total.{m}{part}"
                                for m in mosfets
                                for part in ("", ".id", ".1overf")
                            ),
                            "onoise_total_rrl",
                        ]
                    ),
                )
                whole = [contributions[f"onoise_total.{m}"] ** 2 for m in mosfets] + [
                    contributions["onoise_total_rrl"] ** 2
                ]
                self.assertAlmostEqual(
                    sum(whole) / totals["onoise_total"] ** 2, 1.0, places=9
                )
                for mosfet in mosfets:
                    parts_of = [
                        contributions[f"onoise_total.{mosfet}{part}"] ** 2
                        for part in (".id", ".1overf")
                    ]
                    # Within a few epsilons: ngspice's figures aren't the
                    # same bits on every machine, and on an Apple-silicon
                    # Mac the parts' powers summed to one ULP over the
                    # device's, 3.453718329618533e-07 against
                    # 3.453718329618532e-07 (2026-11-27).
                    total = contributions[f"onoise_total.{mosfet}"]
                    self.assertLessEqual(
                        sum(parts_of), total**2 * (1 + 4 * sys.float_info.epsilon)
                    )

    def test_each_monte_carlo_sample_captures_its_own(self) -> None:
        """Each seed of a session captures its operating point: each MOSFET's
        threshold is the sample's."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                mismatch = tuple(
                    (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
                )
                simulator = _Simulator(
                    pdk, params=mismatch, seed=1, session_seeds=(1, 2), mismatch=True
                )
                outputs = _run(simulator.request(_bench(pdk), [Op()]), pdk, True)
                first, second = (
                    _listed(outputs[f"{seed}_devices.show"].decode()) for seed in (1, 2)
                )
                self.assertEqual(sorted(first), sorted(second))
                for device in (d for d in first if d[0] == "m"):
                    self.assertNotEqual(first[device]["vth"], second[device]["vth"])
                self.assertIn("v(xdut.mid)", _scalars(outputs["2_op.raw"]))

    def test_an_extracted_module_keeps_its_schematics_nets_not_its_wires(
        self,
    ) -> None:
        """Of a module of SPICE text, an extracted block's, the capture keeps
        its schematic's nets, by the nodes that the extraction names them
        by, not the pieces of wire between them; its R and C cards, the
        extraction's parasitics, have no noise of theirs saved."""
        halves = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        pair = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        pair.add("R1", parts.resistor(1e3), a="a", b="mid")
        pair.add("R2", parts.resistor(1e3), a="mid", b="y")
        halves.add("X1", pair.build("pair", [inp("a"), out("y")]), a="a", y="y")
        schematic = halves.build("halves", [inp("a"), out("y")])
        module = circuit_pb2.Module(
            name="halves_extracted",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=schematic.module.ports,
            external_spice=circuit_pb2.ExternalSpice(
                subckt="halves_extracted",
                spice=(
                    ".subckt halves_extracted a y\n"
                    "R0 a XX1.mid.n0 999\n"
                    "R1 XX1.mid.n0 XX1.mid 1\n"
                    "R2 XX1.mid y 1000\n"
                    ".ends\n"
                ),
            ),
        )
        extracted = Block(
            circuit_pb2.Package(top=module.name, modules=[module]),
            schematic=schematic,
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(1.0, ac=1.0), p="in", n="gnd")
        netlist.add("DUT", extracted, a="in", y="out")
        netlist.add("RL", parts.resistor(1e3), a="out", b="gnd")
        bench = netlist.build("bench", [ground("gnd")])
        request = _Simulator(None).request(bench, [Noise("out", "VIN", 1.0, 1e3, 2)])
        self.assertIn("save v(xDUT.XX1.mid)\n", request.deck)
        self.assertNotIn("XX1.mid.n0)", request.deck)
        self.assertIn("save onoise_total_rrl\n", request.deck)
        self.assertNotIn("onoise_total_r.xdut", request.deck)
        outputs = _run(request, None)
        # 1 V over 1 kOhm, then 1 kOhm and the load's 1 kOhm.
        self.assertAlmostEqual(
            _scalars(outputs["0_op.raw"])["v(xdut.xx1.mid)"], 2 / 3, 9
        )
        self.assertEqual(
            sorted(
                v
                for v in _scalars(outputs["0_0_noise.raw"])
                if v.startswith("v(onoise_total")
            ),
            ["v(onoise_total)", "v(onoise_total_rrl)"],
        )

    def test_names_are_those_that_ngspice_gives(self) -> None:
        """The netlister names each device as ngspice flattens it: a PDK
        cell's devices inside its instance, by the PDK's file of them
        (`simulator.cell_devices`), and an element of SPICE's own by its
        path, or alone in the top module."""
        pdk = pdk_lib.load("gf180mcuD")
        devices: list[str] = []
        netlister.circuit(
            _bench(pdk).package,
            pdk.descriptor,
            devices=devices,
            cell_devices=simulator.cell_devices(pdk),
        )
        self.assertEqual(
            sorted(devices),
            sorted(
                [
                    *(
                        f"m.xdut.{stage}.{mosfet}.m0"
                        for stage in ("xx1", "xx2")
                        for mosfet in ("xmp", "xmn1", "xmn2")
                    ),
                    "vvdd",
                    "vvin",
                    "rrl",
                ]
            ),
        )


if __name__ == "__main__":
    unittest.main()
