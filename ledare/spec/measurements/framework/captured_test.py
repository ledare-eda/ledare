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

from ledare.circuit import cards_testing, circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inp, out
from ledare.sim import raw_testing, session_testing
from ledare.spec.conditions import Condition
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
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice import request_pb2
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
# Each output of `test_the_capture_leaves_every_other_output_as_it_was` on
# x86_64, by its sha256. Originally recorded from simulator.py's requests on
# main (`0a6b525d8`) and recorded again on x86_64 when every compiled deck
# enabled `klu_refine=apply klu_refine_kcl=on` for DC KLU solves
# (docs/internal/decisions/netlists_and_simulation.md, "Every deck enables DC
# KLU residual refinement ..."): `stress_*.show`, SPARSE `noise` plots, and
# driven `sky130A` `0_0.raw` kept their exact bytes, while KLU-refined DC
# operating points (and subsequent AC/tran/capture outputs) moved by at most
# 4.92e-10 on sky130A (`samples` `2_op.raw`) and 3.97e-11 on gf180mcuD
# (`samples` `2_1.raw`). Recorded again on x86_64 when every transient took
# `option trtol=1` (ledare/toolbox/ngspice/docs/decisions.md, "A transient's
# step control holds its estimate ..."): only sky130A's `tran from other
# values` `0_0.raw` moved, from 68 to 69 time points, its series' means over
# the transient moving by about 4.6e-5 of their peaks and its final values
# by about 1.5e-4 of them; every other output kept its bytes.
_RECORDED: dict[tuple[str, str], dict[str, str]] = {
    ("sky130A", "op and ac"): {
        "0_0.raw": "94f35896864d69b675782426ea1a08b68a4bad0cec712c829c7c65e3bd3e3ef5",
        "0_1.raw": "a9d981e91fa75fbc00373462dfb936273ccad1348653e5183a8f90df6a18c353",
        "0_devices.show": "db7bfd139c570570bdbedcf002673f5c93993fb089a0948e8aac6682fbc48d9f",
        "0_op.raw": "d70e0225a7d61a864891b6a4a677696858551ad3e94f49520220289dcd5f1736",
    },
    ("sky130A", "driven"): {
        "0_0.raw": "c18d9512cf2a1221b67e718e7388ca626d295de47c9d05b7eef39e3b8abe2db2",
        "0_1.raw": "20f155de917fad98c416411a460787895d7e22ed959dca92f99d421b33303e99",
        "0_devices.show": "bbabf2b129df5c885d86bb024a40ff381f713283eb30cca7986155ce6d4ecc05",
        "0_op.raw": "8e362bcab494adcfc37ae4f95ba649d46bfc77f85b70eeb62ebf1bb21441ddc5",
    },
    ("sky130A", "dc"): {
        "0_0.raw": "33f2aad8a8bf803ce3f002f87241474b8d30487ced14911e1e47185ab5c8b2f1",
        "0_devices.show": "db7bfd139c570570bdbedcf002673f5c93993fb089a0948e8aac6682fbc48d9f",
        "0_op.raw": "1e998ea07cfcb4fd3960b582fc2c13e2f63ddf8dc8269abf63e4e5fceec4d090",
    },
    ("sky130A", "tran"): {
        "0_0.raw": "e0257761a1f5f196c0c49c497c0c222f56bfc95df046a8589366ee659bee10d5",
        "0_devices.show": "db7bfd139c570570bdbedcf002673f5c93993fb089a0948e8aac6682fbc48d9f",
        "0_op.raw": "1e998ea07cfcb4fd3960b582fc2c13e2f63ddf8dc8269abf63e4e5fceec4d090",
    },
    ("sky130A", "tran from other values"): {
        "0_0.raw": "705e6dc6dd5ba4b6db99289d29736da92710984908b2645b57a86db55a3177e4",
        "0_devices.show": "db7bfd139c570570bdbedcf002673f5c93993fb089a0948e8aac6682fbc48d9f",
        "0_op.raw": "21353926034cb2538ee2ec6902ac642a07a15455d1d13ef01c7321c50a8c3210",
    },
    ("sky130A", "noise"): {
        "0_0.raw": "67c805dcea4d495730ba07abf01d6bb716bdaf3cb7bf63cd3ffcb4337f39650e",
        "0_1.raw": "c335cd9e9e2530d8cfd20b66932309300598bed932c54527a2799e3b911d60b0",
        "0_1_noise.raw": "654a7dca5e8bf58d871f01fc48001834cb1f8ec6a7cd12b2cdbe9aedece6021d",
        "0_devices.show": "809119966e9e4093b265c339da51a91976ee98227668ac056d246fa78aa99845",
        "0_op.raw": "2ee8f2145519efdadd64abed518c102068cbcc04e6d9ee18d0c5469356b74a6b",
    },
    ("sky130A", "samples"): {
        "1_0.raw": "5ed38eadf094c396585fb79f737e1a7dddab4f764e7ba5320e09305c54729899",
        "1_1.raw": "dcb4ff69b4c3926cfd7f58390b8ccfe891819e212cce38fbe82cc8afb9e52c19",
        "1_devices.show": "7d88a211b99d47fc51625c1e690a03f8f88802a139e49826a3b33dba81a01441",
        "1_op.raw": "c6003c9840d039cd2188879d7799020b946adfa9ec6770df3c022d8c0e26dfdd",
        "2_0.raw": "e7d6e04cfda71cd4274303e45f0179194368474ab0bd3dfc1aa350c8df3fd176",
        "2_1.raw": "b17d7325a2bfa44c956462d3745ab8fe12e058b3cd3a8fc93cc26132b9b28c1c",
        "2_devices.show": "dffa5cc8b8b4b7f3915b15a62ba3acee1d36277e46deba3cfe8c06883c8af770",
        "2_op.raw": "fc0accbc63686d13fed6c201d5ae3624ec9c62d886157451eddc091bbfc5bfae",
    },
    ("gf180mcuD", "op and ac"): {
        "0_0.raw": "5dd676928cc69c3ad2c8d108bca70b5f9e54ab240876889240188743d53f8521",
        "0_1.raw": "694230d8f4f3c88a96679dd99e812ba6ad16bc74f7b2b328409c38037a40e693",
        "0_devices.show": "1f768622126008ebc62381a63767e9428b1ab16d0e328ad354c556e4446a22af",
        "0_op.raw": "1b7e6434f70d6c35edbe589d9a4905099f8d8ef333c719249c715327967843c1",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "driven"): {
        "0_0.raw": "5a1f9d778095472830584ab4247f8154d831f664dc91cad691d678c26e05bf17",
        "0_1.raw": "d13b0be5d7a3fa0577292ebd1f6636b7bb782f214a551cc6085b7cfa5dd1c90d",
        "0_devices.show": "0f32cfc55f9e78e150eb9dc2269d0014ef3cec120b56b88f7694e253f4c74448",
        "0_op.raw": "2449399788848f258573b63598315a3ee0e250d6cb6e3879bdc98ff865b7bf8c",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "dc"): {
        "0_0.raw": "1ef42974f2e158cf1d91eebd63e2a5bbd80b2afe08b8e9852f7ae029ee899a29",
        "0_devices.show": "5abe14f70ab0ab6b86a447077f828fc48c573b8a7ed360d46df1ff4dc362aa7d",
        "0_op.raw": "99c5d2a1e2bc62d3bcf1a138f7d8aeedc5bee640f1a6131d13ebe6195e276eab",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "tran"): {
        "0_0.raw": "4f20ce9b24410086e8450204afdb91e6375a558d2f5ab6f861a9e392265605c2",
        "0_devices.show": "5abe14f70ab0ab6b86a447077f828fc48c573b8a7ed360d46df1ff4dc362aa7d",
        "0_op.raw": "99c5d2a1e2bc62d3bcf1a138f7d8aeedc5bee640f1a6131d13ebe6195e276eab",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "tran from other values"): {
        "0_0.raw": "86dd15f8ace8169578c853f571905a84335911c56f1ea8a589def6a27e99a8cc",
        "0_devices.show": "5abe14f70ab0ab6b86a447077f828fc48c573b8a7ed360d46df1ff4dc362aa7d",
        "0_op.raw": "9e84b732623238f277e747f4e3facef6a60de06551f3a0841926e8ede72f5d9e",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "noise"): {
        "0_0.raw": "b84163279aa8a7369fd481d32263e6836e665d0d895996431639a55b685cfe26",
        "0_1.raw": "6384de638c7deec7dfec019922c91c4224592a6f6a9d3d25e84943bb8fd33476",
        "0_1_noise.raw": "d0d2505f5143aeba6c97582b6464881121415074e50985d2f5bda31cb8218437",
        "0_devices.show": "8c242bc3e0d7f76c691ae50a99e4a1773bd99f99958061b629463db1f5db5265",
        "0_op.raw": "fb9d1fe41c575c84a0d87ef9488fff58b5f3ed2c622606169c49bceb5a21ad77",
        "stress_0.show": "4916f3734aaa758dbb642883a46407f5784e7cd668fd063f1c3a8cbac28e3371",
    },
    ("gf180mcuD", "samples"): {
        "1_0.raw": "1d2acd04b85501d49851282e4f927737511711a4a43170df664a86b948713034",
        "1_1.raw": "0584a64302a05f7ae56d1d9174e0fb0a6f09a29e7510899879d383b65131a4b3",
        "1_devices.show": "fb865033e79b2a310d0ca9774c4c4b9757bb6032f8c5ea45c63c5416514e7909",
        "1_op.raw": "4cb903785fee84553264d3bd969cf16fd588cb1721cf8735af2b0e0fe3cba512",
        "2_0.raw": "56441506bd7f548feafce798bc4be2eee3f0d77bf3a07ffade510c2ceb843095",
        "2_1.raw": "ee3415c9d8e4242a0f21ab9e73de19ae1ca70f3b0be30055c9d90c4fae1c7e44",
        "2_devices.show": "a7c855cf705694c3b03d1e8ccc554b2a7c3912d1cc9949358d9d4be76fecf9c9",
        "2_op.raw": "3253310e39a06f2a43efbfa1c051f1c6f654783f8a30998c9ad745f1cbaf71b3",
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
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {w}, l = {length})
        nmos("MN1", "core", d = net("y"), g = net("a"), s = net("n1"), b = net("vss"), w = {w}, l = {length})
        nmos("MN2", "core", d = net("n1"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {length})
    """


buffer = schematic_script(
    "buffer",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stage"), a = net("a"), y = net("mid"), vdd = net("vdd"), vss = net("vss"))
    instance("X2", child("stage"), a = net("mid"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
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
) -> measured.Alone:
    (planned,) = measured.compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(tuple(analyses), drives=tuple(drives)))],
        condition,
        session_seeds=session_seeds,
    )
    return measured.alone(planned, condition.pdk)


def _run(
    request: request_pb2.SessionRequest, pdk: Pdk, mismatch_models: bool = False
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
    request: request_pb2.SessionRequest,
) -> request_pb2.SessionRequest:
    """`request` as the deck was before the capture: without each seed's
    capture (from its `destroy all` to its `unset` of its variables, and the
    restore of the save list after it), the saves of each device's noise and
    the writes of the totals, and the outputs of all of them, and its
    sequence of analyses of the plots that it keeps. It keeps the
    noise analyses' points per summary, which the deck had not before the
    capture, as the solver kernel runs no other form of a noise analysis than
    the deck compiler's; the summary adds the totals' plot and leaves the
    spectra as they were, to the byte, as this test held of the deck without
    it before the kernel refused that form."""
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
    found = request_pb2.SessionRequest()
    found.CopyFrom(request)
    found.deck = "\n".join(kept)
    del found.outputs[:]
    found.outputs.extend(o for o in request.outputs if not _CAPTURED.match(o.name))
    # The sequence of its analyses, each of the plots that it still writes,
    # by their places among the outputs that it keeps, and no capture.
    placed = {output.name: at for at, output in enumerate(found.outputs)}
    for analysis in found.analyses:
        plots = [
            placed[request.outputs[plot].name]
            for plot in analysis.plots
            if request.outputs[plot].name in placed
        ]
        del analysis.plots[:]
        analysis.plots.extend(plots)
    del found.captures[:]
    return found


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
                    mismatch = planned.member.set == "mismatch"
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
                probes = ["DUT/mid", "DUT/X1/n1", "DUT/X2/n1"]
                fixture = fixture_proto(bench)
                planned = measured.compiled(
                    fixture,
                    [simulation_proto(Simulation((Op(),), probes=tuple(probes)))],
                    Condition(pdk),
                )
                ((probed,),) = (
                    measured.simulated(planned, fixture, pdk, timeout=300)
                    .read()
                    .sessions
                )
                for vector, probe in zip(inner, probes, strict=True):
                    *inside, net = probe.split("/")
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
                outputs = _run(planned.request, pdk, planned.member.set == "mismatch")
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
        """Of a module of cards, an extracted block's, the capture keeps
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
            cards=cards_testing.cards(
                (
                    ".subckt halves_extracted a y\n"
                    "R0 a XX1.mid.n0 999\n"
                    "R1 XX1.mid.n0 XX1.mid 1\n"
                    "R2 XX1.mid y 1000\n"
                    ".ends\n"
                )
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
                    netlister_testing.devices(_bench(pdk).package, pdk, cells),
                    _DEVICES[name],
                )


if __name__ == "__main__":
    unittest.main()
