# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every deck's capture of its operating point (the deck compiler's,
ledare/toolbox/ngspice/compile/deck.rs; docs/simulations.md, "What every simulation
keeps of its operating point"): once a seed, after its analyses, the nets
inside the testbench's instances, its devices' quantities, and of a noise
analysis each device's contribution to its totals, leaving every other
output as it was, to the byte, on both PDKs. ledare/sim/capture_test.py
held simulator.py's capture to the same until step 8 of
proposals/done/measurement_api.md deleted it; the devices' names by which
ngspice lists them, and each case's whole outputs, are those that its
netlister and simulator.py gave on main (`0a6b525d8`).

What the tests read the outputs with is the tests' own (`_listed`, and
ledare/sim/raw_testing.py), apart from the sign-off's readers of them."""

from __future__ import annotations

import hashlib
import math
import platform
import re
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inp, out
from ledare.sim import raw_testing, session_pb2, session_testing
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Drive,
    Noise,
    Op,
    Simulation,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import results_of, simulation_proto
from ledare.toolbox.ngspice.compile import netlister_testing

_PDKS = ("sky130A", "gf180mcuD")
# The quantities that each MOSFET's entry of a listing has.
_MOSFET = ("id", "vgs", "vds", "vbs", "vth", "vdsat", "gm", "gds", "gmbs")
_MOSFET += ("cgg", "cgs", "cgd")
# The last line of a capture's own, which unsets its variables.
_UNSET = "unset ledare_status ledare_point ledare_listed"
# The names of the capture's outputs.
_CAPTURED = re.compile(r"^(m\d+_)?\d+_(op\.raw|devices\.show|\d+_noise\.raw)$")
# `_bench`'s MOSFETs by the names that ngspice gives them, which the
# netlister gave them on main, of each PDK's file of its cells' devices.
_MOSFETS = {
    "gf180mcuD": [
        f"m.xdut.{stage}.{mosfet}.m0"
        for stage in ("xx1", "xx2")
        for mosfet in ("xmn1", "xmn2", "xmp")
    ],
    "sky130A": [
        f"m.xdut.{stage}.{mosfet}.msky130_fd_pr__{kind}_01v8"
        for stage in ("xx1", "xx2")
        for mosfet, kind in (("xmn1", "nfet"), ("xmn2", "nfet"), ("xmp", "pfet"))
    ],
}
# `_bench`'s devices that ngspice builds, in the netlist's order, as
# netlister.py named them on main (`0a6b525d8`): its MOSFETs, its load and
# its sources.
_DEVICES = {
    name: [*mosfets, "rrl", "vvdd", "vvin"] for name, mosfets in _MOSFETS.items()
}
# Each output that simulator.py's request of each case of
# `test_the_capture_leaves_every_other_output_as_it_was` gave on main
# (`0a6b525d8`), by its sha256: the deck compiler's request of the case is
# that request to the byte (recorded beside it), so its outputs are these
# exactly, as ngspice gives the same bytes of the same deck on a machine, as
# the readings that the Python wrote (framework_tests/private's
# python_baselines) hold too.
_RECORDED: dict[tuple[str, str], dict[str, str]] = {
    ("sky130A", "op and ac"): {
        "0_0.raw": "79e850e64e56a1b1b8a2f5c3b9f512478f184be1562953127dfaaa7aec7876cc",
        "0_1.raw": "51d0a997579488a179e9e6037e4691ab995fa6d4112b13de598139c2b0ddc9a0",
        "0_devices.show": "d4aa6d789ef6cdc1e493d4ce450b1350123bb6fbc4ea61670e600e35681c7c99",
        "0_op.raw": "ffae11129dd15073cbd55cd799a57b4df7a77f53c0cce9f03ec280a0bc3ea942",
    },
    ("sky130A", "driven"): {
        "0_0.raw": "c18d9512cf2a1221b67e718e7388ca626d295de47c9d05b7eef39e3b8abe2db2",
        "0_1.raw": "f84e20fe1cb95442d8ed40e922b6ad11df20d5ad4cf4cb098ca07c6c8545a6bd",
        "0_devices.show": "9f5166866a55f1f380517c705f48942bc86742391a6b2e21f4fae04748fb0d6e",
        "0_op.raw": "e768a35955a01bf88a35b33355b37ad352c99d6e172a59da86ab47225fd26702",
    },
    ("sky130A", "dc"): {
        "0_0.raw": "f32c8ead16f37d5739a9b1c73dc9e039cc13d2adec549e74b0f8b854eb077bec",
        "0_devices.show": "d4aa6d789ef6cdc1e493d4ce450b1350123bb6fbc4ea61670e600e35681c7c99",
        "0_op.raw": "901b07961698f1b8b315fb223a5cc8b729365f65ab7863d9573b3c424019d3c1",
    },
    ("sky130A", "tran"): {
        "0_0.raw": "1b3cb5ef6fe741b444984056ae2e3d0d98d04acd16bbeb334d0297a1b508aae8",
        "0_devices.show": "d4aa6d789ef6cdc1e493d4ce450b1350123bb6fbc4ea61670e600e35681c7c99",
        "0_op.raw": "901b07961698f1b8b315fb223a5cc8b729365f65ab7863d9573b3c424019d3c1",
    },
    ("sky130A", "tran from other values"): {
        "0_0.raw": "dd1ea79270d8aa85f16b26030f1cef9a8059582e6653b8d805ae9298e344b436",
        "0_devices.show": "d4aa6d789ef6cdc1e493d4ce450b1350123bb6fbc4ea61670e600e35681c7c99",
        "0_op.raw": "40d7fb60f0f0ff405a3d24c912450b131bef72d21cbd32e00db6a5fadb98084b",
    },
    ("sky130A", "noise"): {
        "0_0.raw": "e6d21c83561e05b78e7e8e6903c0d74d7ba49c213b4503ac5df59da6c07522df",
        "0_1.raw": "c335cd9e9e2530d8cfd20b66932309300598bed932c54527a2799e3b911d60b0",
        "0_1_noise.raw": "654a7dca5e8bf58d871f01fc48001834cb1f8ec6a7cd12b2cdbe9aedece6021d",
        "0_devices.show": "809119966e9e4093b265c339da51a91976ee98227668ac056d246fa78aa99845",
        "0_op.raw": "2ee8f2145519efdadd64abed518c102068cbcc04e6d9ee18d0c5469356b74a6b",
    },
    ("sky130A", "samples"): {
        "1_0.raw": "cf6e8835b7534d720c187eb368f943299eef68a4d728134d8206292ededb6e6b",
        "1_1.raw": "e356652bbe24cb035d896380cfdc6e3b4bb33e9b9f5a041cbee0bdff2792f04b",
        "1_devices.show": "a746741a8332ffc01a1ca365187e89b17ac2985600bd2d91a9f0d27397cfeda2",
        "1_op.raw": "8e27952aa2196efcd1aa5b07d97fefce681fe21da64c0550ed5ffa8357fdbdae",
        "2_0.raw": "eef8871f48cb2d476d2580d6f6c83a277103edc9eff349dc6ebc13ffd6267e56",
        "2_1.raw": "4496a0bc8816a343f40af9ac3d8c091cad24c49ef7bb79ed7d1fc9a51897703c",
        "2_devices.show": "9d33227244822e3712b39a57bfd8e3406c1dc8ac4babdac28d125cb105250b42",
        "2_op.raw": "b5ff1d0e0d7316c118f7327247870191f9b9e48151d8c26492dd820159a5495f",
    },
    ("gf180mcuD", "op and ac"): {
        "0_0.raw": "496a27ee91d9688c709975560652390b0d90c17b160a6a5cdce9c3efffb97c6a",
        "0_1.raw": "b7ec05c68a033af6fecfe492f3e5f6f2b20b1a0c442d208d6be1736f3131b079",
        "0_devices.show": "1ee0319422ed0c0e5fe7fbb652521163e4935dc1ad5cccbbcfc014fedeb3c38a",
        "0_op.raw": "390fd74c63e146b431b6be11e59d36f1e1b19c480f8c7d1adeec85c670aba46b",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "driven"): {
        "0_0.raw": "0181d197fbb7736b5569c7cafa6aa7f3b42eb337ca556a9feb1af644b6ba4027",
        "0_1.raw": "4673dd9ae75ce01817a3f65afd3f0e21ea9a1a5219d40bad44322153c26200e3",
        "0_devices.show": "5d4dbe68ef9f2b841ca0e6551328384741af7b07b53be6e9fd7acdd757a4b33d",
        "0_op.raw": "229fb9090b90ba0e12df86976dae38d98a2359fd32f8167184497e4aba63797d",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "dc"): {
        "0_0.raw": "6d3bb98652e85689d1347765d851c8dcfbd962898a21d18a2e763de268f55f30",
        "0_devices.show": "4d0759fbd08f1078e28bd4094382e1ae28ea9de5eb3ba8189a85bba76a04e4a7",
        "0_op.raw": "e7bcfc6eb58161c2b965b363a64784b829557cafef8b715953351d4d1501a0eb",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "tran"): {
        "0_0.raw": "97fc43da83bb78ae5950dad8ab24ca5748e146fae0abf3a1f8d18098781ff383",
        "0_devices.show": "4d0759fbd08f1078e28bd4094382e1ae28ea9de5eb3ba8189a85bba76a04e4a7",
        "0_op.raw": "e7bcfc6eb58161c2b965b363a64784b829557cafef8b715953351d4d1501a0eb",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "tran from other values"): {
        "0_0.raw": "7958e7aeecb5fea274ce22387e20adcfac7709f1ed39c75ef04bee068734d110",
        "0_devices.show": "4d0759fbd08f1078e28bd4094382e1ae28ea9de5eb3ba8189a85bba76a04e4a7",
        "0_op.raw": "0b59e038f2e5c59ceb8bcba9abcf9ada7e635bd2bc3f5952b683eaa17d665563",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "noise"): {
        "0_0.raw": "3f3b04884606553f404de97c501f9ee5d02451688cf899148a99bb2935ae00f9",
        "0_1.raw": "6384de638c7deec7dfec019922c91c4224592a6f6a9d3d25e84943bb8fd33476",
        "0_1_noise.raw": "d0d2505f5143aeba6c97582b6464881121415074e50985d2f5bda31cb8218437",
        "0_devices.show": "8c242bc3e0d7f76c691ae50a99e4a1773bd99f99958061b629463db1f5db5265",
        "0_op.raw": "fb9d1fe41c575c84a0d87ef9488fff58b5f3ed2c622606169c49bceb5a21ad77",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "samples"): {
        "1_0.raw": "8429b7e9d7be201fba7177df7dfabc849be4f54fe958815a58b6f83be5931f48",
        "1_1.raw": "e2eca07c6202005caa158f6038971712907b07ab246d49dd95c9df655ebc8382",
        "1_devices.show": "6b7344803fad2f70de73fcc57cb1f94e01bb86efb4dcb8efaae6b4de32a63ff3",
        "1_op.raw": "0ce7ff179b75dfd1e397fab7556cca43605bfa40ed722096815f21834bb3b615",
        "2_0.raw": "ccc5cb266bc22487f487991a38eb388c29942c567424d4b5f14c77cbc4e0f460",
        "2_1.raw": "085fce4176e4fb2a9a671ed7f2c4d4701e6c7c73231bdc64da418f53b9e6b566",
        "2_devices.show": "c75424673c61e2ef619a62aed1ad2da6ebada62cde2359099116b9df9ca95c55",
        "2_op.raw": "ee4b7450b4aef48d9243e15c1cb3717fe0141d7d60c63ad7e8ec820626b1019c",
        "stress_1.show": "0289e9c510e66cafcdde8df6056b088444cd2347f4c381dd18f21e2034eb3162",
        "stress_1n.show": "e0a544d3f1b927f573021d47abaf3771cc4937b530f6cc8230ecab7e2603bdd4",
        "stress_2.show": "c5271d0c42c6571bb797f22b51add0ba7b9a39b05ea6f65d6a66af310619a440",
        "stress_2n.show": "c7972e4bcf7e2a88ccda73946b4dcb200e56a31d9695864416fe5081980720b1",
    },
}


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
    drive_ = (
        None
        if pulsed_from is None
        else parts.pulse(pulsed_from * vdd, vin_fraction * vdd, delay_s=1e-9)
    )
    netlist.add(
        "VIN",
        parts.vsource(vin_fraction * vdd, ac=1.0, transient=drive_),
        p="in",
        n=GROUND,
    )
    netlist.add("RL", parts.resistor(1e4), a="out", b=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _compiled(
    bench: Block,
    analyses: Sequence[Analysis],
    condition: Condition,
    *,
    drives: Sequence[Drive] = (),
    session_seeds: Sequence[int] = (),
) -> protocol_pb2.PlannedSimulation:
    (planned,) = measured.compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(tuple(analyses), drives=tuple(drives)))],
        condition,
        session_seeds=session_seeds,
    )
    return planned


def _run(
    request: session_pb2.SessionRequest, pdk: Pdk, mismatch_models: bool = False
) -> dict[str, bytes]:
    """The outputs of `request`, by their names, as ngspice wrote them with
    the copy of `pdk`'s models, or of its models that deal mismatch, a plot
    without its lines that differ from run to run; held, as a solver action
    holds them, by the kernel, which they are replayed through
    (`session_testing.simulated`)."""
    root = pdk_lib.mismatch_root(pdk) if mismatch_models else pdk_lib.models_root(pdk)
    with tempfile.TemporaryDirectory(prefix="captured-test-") as directory:
        return session_testing.simulated(request, root, Path(directory), timeout=300)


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


def _plot(raw: bytes) -> raw_testing.Plot:
    (plot,) = raw_testing.plots(raw)
    return plot


def _scalars(raw: bytes) -> dict[str, float]:
    plot = _plot(raw)
    return {name: float(vector[0].real) for name, vector in plot.vectors.items()}


class CaptureTest(unittest.TestCase):
    def test_the_capture_leaves_every_other_output_as_it_was(self) -> None:
        """Each analysis's plot, and each read-back of the stress, is the
        same, to the byte, as that of the deck without the capture: of
        operating points and AC analyses, which a session may share, alone
        and driven, of a DC sweep, a transient and a noise analysis, and of
        Monte Carlo samples that deal mismatch, on both PDKs."""
        cases: Sequence[tuple[str, Sequence[Analysis], Sequence[Drive], bool]] = (
            ("op and ac", (Op(), Ac(1e3, 1e9, 5)), (), False),
            ("driven", (Op(), Ac(1e3, 1e9, 5)), (drive("VIN", 0.1, ac=1.0),), False),
            ("dc", (Dc("VIN", 0.0, 1.0, 0.05),), (), False),
            ("tran", (Tran(1e-10, 2e-9),), (), False),
            ("tran from other values", (Tran(1e-10, 2e-9),), (), False),
            ("noise", (Op(), Noise("out", "VIN", 1e3, 1e9, 5)), (), False),
            ("samples", (Op(), Ac(1e3, 1e9, 5)), (), True),
        )
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            for case, analyses, drives, samples in cases:
                bench = _bench(pdk, pulsed_from=0.8 if "other" in case else None)
                with self.subTest(pdk=name, case=case):
                    planned = (
                        _compiled(
                            bench,
                            analyses,
                            Condition(pdk, sample=1, mismatch=True),
                            drives=drives,
                            session_seeds=(1, 2),
                        )
                        if samples
                        else _compiled(bench, analyses, Condition(pdk), drives=drives)
                    )
                    mismatch = planned.session.mismatch_models
                    self.assertEqual(mismatch, samples)
                    before = _without_capture(planned.request)
                    self.assertNotIn("_op.raw", before.deck)
                    captured = _run(planned.request, pdk, mismatch)
                    alone = _run(before, pdk, mismatch)
                    self.assertTrue(alone)
                    for output, raw in alone.items():
                        self.assertEqual(captured[output], raw, output)
                    self.assertEqual(
                        sorted(set(captured) - set(alone)),
                        sorted(
                            o.name
                            for o in planned.request.outputs
                            if _CAPTURED.match(o.name)
                        ),
                    )
                    # The whole result, the capture's outputs among them, as
                    # simulator.py's request gave it on main: its outputs'
                    # names, then each output's bytes, by its sha256, named.
                    recorded = _RECORDED[(name, case)]
                    self.assertEqual(sorted(captured), sorted(recorded))
                    # Historical hashes were recorded on x86; the live
                    # comparison above holds on every supported CPU.
                    if platform.machine().lower() in ("x86_64", "amd64"):
                        for output, raw in captured.items():
                            self.assertEqual(
                                hashlib.sha256(raw).hexdigest(),
                                recorded[output],
                                output,
                            )

    def test_a_capture_that_fails_keeps_the_analyses_and_says_so(self) -> None:
        """A DC sweep that converges, of a source whose own DC value no
        solve of ngspice's reaches, 1e300 V: the capture's `op` fails, and
        the session doesn't, its sweep the same to the byte as without the
        capture, its operating point the marker of none, on both PDKs."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                vdd = pdk.device_class("core").nominal_supply
                bench = _bench(pdk, vin_fraction=1e300 / vdd)
                request = _compiled(
                    bench, [Dc("VIN", 0.0, vdd, vdd / 10)], Condition(pdk)
                ).request
                outputs = _run(request, pdk)
                alone = _run(_without_capture(request), pdk)
                self.assertEqual(outputs["0_0.raw"], alone["0_0.raw"])
                sweep = _plot(alone["0_0.raw"])
                self.assertEqual(len(sweep.vectors[sweep.variables[0]]), 11)
                point = _plot(outputs["0_op.raw"])
                self.assertEqual(point.name, "Operating Point")
                self.assertEqual(point.variables, ["no_operating_point"])
                self.assertEqual(float(point.vectors["no_operating_point"][0]), 1.0)
                self.assertEqual(outputs["0_devices.show"], b"no operating point\n")

    def test_the_operating_point_is_every_sources_dc_value(self) -> None:
        """After a transient whose sources start other than at their DC
        values, the capture is of the circuit at its sources' DC values,
        not the transient's start."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                vdd = pdk.device_class("core").nominal_supply
                bench = _bench(pdk, pulsed_from=0.8)
                outputs = _run(
                    _compiled(bench, [Tran(1e-10, 2e-9)], Condition(pdk)).request, pdk
                )
                point = _scalars(outputs["0_op.raw"])
                self.assertAlmostEqual(point["v(in)"], 0.45 * vdd, places=12)
                self.assertAlmostEqual(point["v(vdd)"], vdd, places=12)
                transient = _plot(outputs["0_0.raw"])
                self.assertAlmostEqual(
                    float(transient.vectors["v(in)"][0].real), 0.8 * vdd, places=9
                )
                self.assertAlmostEqual(
                    float(transient.vectors["v(vdd)"][0].real), 1.1 * vdd, places=9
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
        pdk = pdk_testing.load("gf180mcuD")
        request = _compiled(bench, [Op()], Condition(pdk)).request
        self.assertEqual(len(f"v(xDUT.{longest})"), 500)
        self.assertIn(f"save v(xDUT.{longest})\n", request.deck)
        self.assertNotIn(f"v(xDUT.{longer})", request.deck)
        outputs = _run(request, pdk)
        point = _scalars(outputs["0_op.raw"])
        self.assertAlmostEqual(point[f"v(xdut.{longest})"], 0.75, places=9)
        self.assertEqual(
            _run(_without_capture(request), pdk)["0_0.raw"], outputs["0_0.raw"]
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
                pdk = pdk_testing.load(name)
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
                outputs = _run(_compiled(bench, [Op()], Condition(pdk)).request, pdk)
                listed = _listed(outputs["0_devices.show"].decode())
                point = _scalars(outputs["0_op.raw"])

                def v(net: str, point: dict[str, float] = point) -> float:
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
                pdk = pdk_testing.load(name)
                bench = _bench(pdk)
                outputs = _run(
                    _compiled(bench, [Ac(1e3, 1e6, 2)], Condition(pdk)).request, pdk
                )
                point = _scalars(outputs["0_op.raw"])
                inner = ["v(xdut.mid)", "v(xdut.xx1.n1)", "v(xdut.xx2.n1)"]
                self.assertEqual(
                    sorted(point),
                    sorted(["i(vvdd)", "i(vvin)", "v(in)", "v(out)", "v(vdd)", *inner]),
                )
                probes = ["DUT.mid", "DUT.X1.n1", "DUT.X2.n1"]
                fixture = fixture_proto(bench)
                planned = measured.compiled(
                    fixture,
                    [simulation_proto(Simulation((Op(),), probes=tuple(probes)))],
                    Condition(pdk),
                )
                ((probed,),) = results_of(
                    measured.simulated(planned, fixture, pdk, timeout=300)
                ).sessions
                for vector, probe in zip(inner, probes, strict=True):
                    *inside, net = probe.split(".")
                    self.assertAlmostEqual(
                        point[vector], probed.scalar_v(net, inside), places=9
                    )

    def test_each_device_is_listed_with_its_quantities(self) -> None:
        """`<seed>_devices.show` lists every MOSFET, by the name that ngspice
        gives it, which the netlister gave it on main, with its quantities,
        and every voltage source with its current."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                outputs = _run(
                    _compiled(_bench(pdk), [Op()], Condition(pdk)).request, pdk
                )
                listed = _listed(outputs["0_devices.show"].decode())
                mosfets = sorted(_MOSFETS[name])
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
                pdk = pdk_testing.load(name)
                request = _compiled(
                    _bench(pdk), [Noise("out", "VIN", 1e3, 1e9, 5)], Condition(pdk)
                ).request
                # As ngspice writes a plot of voltages, `v(onoise_total)`.
                totals = {
                    vector.removeprefix("v(").removesuffix(")"): value
                    for vector, value in _scalars(
                        _run(request, pdk)["0_0_noise.raw"]
                    ).items()
                }
                contributions = {
                    vector: value
                    for vector, value in totals.items()
                    if vector.startswith(("onoise_total.", "onoise_total_"))
                }
                mosfets = _MOSFETS[name]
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
                pdk = pdk_testing.load(name)
                planned = _compiled(
                    _bench(pdk),
                    [Op()],
                    Condition(pdk, sample=1, mismatch=True),
                    session_seeds=(1, 2),
                )
                outputs = _run(planned.request, pdk, planned.session.mismatch_models)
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
        pdk = pdk_testing.load("gf180mcuD")
        request = _compiled(
            bench, [Noise("out", "VIN", 1.0, 1e3, 2)], Condition(pdk)
        ).request
        self.assertIn("save v(xDUT.XX1.mid)\n", request.deck)
        self.assertNotIn("XX1.mid.n0)", request.deck)
        self.assertIn("save onoise_total_rrl\n", request.deck)
        self.assertNotIn("onoise_total_r.xdut", request.deck)
        outputs = _run(request, pdk)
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
        cell's devices inside its instance, by the PDK's file of them, and
        an element of SPICE's own by its path, or alone in the top module;
        the whole list, in its order, as netlister.py named them on main."""
        files = runfiles.Create()
        assert files is not None
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                path = files.Rlocation(
                    own_path(f"pdks/{name}/{name}_cell_devices.binpb")
                )
                assert path is not None
                with open(path, "rb") as file:
                    cells = cell_devices_pb2.CellDevices.FromString(file.read())
                self.assertEqual(
                    netlister_testing.devices(
                        _bench(pdk).package, pdk.descriptor, cells
                    ),
                    _DEVICES[name],
                )


if __name__ == "__main__":
    unittest.main()
