# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sandbox test with NO `//ledare/pdk:cell_devices` in runfiles proving that
`compile_rust.py`'s runfiles lookup is strictly lazy and Noise-only
(proposals/done/measurement_api.md Step 4i):

- Non-Noise plans (`Op`, `Dc`, `Ac`, `Tran`, Monte Carlo) compile cleanly with
  `cell_devices=None` even when no `<pdk>_cell_devices.binpb` file exists in
  the test's Bazel runfiles.
- A `Noise` plan with `cell_devices=None` fails loudly with `FileNotFoundError`
  pointing to `//ledare/pdk:cell_devices`.
- A `Noise` plan with explicit `cell_devices` succeeds without any runfile.
"""

from __future__ import annotations

import unittest
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.spec.conditions import nominal
from ledare.spec.measurements import program, protocol_pb2
from ledare.spec.measurements.framework import compile_rust
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Dc,
    Fixture,
    Noise,
    Op,
    Results,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import pack
from ledare.spec.measurements.roles_pb2 import Net

_GF = pdk_testing.load("gf180mcuD")


def _bench() -> Block:
    core = _GF.device_class("core")
    stage_nl = Netlist()
    stage_nl.add(
        "M1",
        core.nmos(w=core.min_width_nm * 2, l=core.min_length_nm),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    stage = stage_nl.build("stage", [inp("g"), out("d"), ground("s")])

    nl = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    nl.add("VIN", parts.vsource(0.9, ac=1.0), p="inp", n="gnd")
    nl.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
    nl.add("R1", parts.resistor(1e3), a="inp", b="out")
    nl.add("XM", stage, g="inp", d="vdd", s="gnd")
    return nl.build("bench", [ground("gnd")])


class _FixedPlan:
    parameters = AmplifierOffsetParameters
    result = AmplifierOffsetResult

    def __init__(self, sims: tuple[Simulation, ...]) -> None:
        self._sims = sims

    def plan(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
    ) -> tuple[Simulation, ...]:
        return self._sims

    def extract(
        self,
        parameters: AmplifierOffsetParameters,
        fixture: Fixture,
        results: Results,
    ) -> AmplifierOffsetResult:
        return AmplifierOffsetResult(offset=Quantity(value=0.0, unit="V"))


class CompileExtensionNoCellDevicesTest(unittest.TestCase):
    def test_sandbox_has_no_cell_devices_runfile(self) -> None:
        rf = runfiles.Create()
        found = (
            rf.Rlocation(own_path("pdks/gf180mcuD/gf180mcuD_cell_devices.binpb"))
            if rf is not None
            else None
        )
        self.assertTrue(
            found is None or not Path(found).exists(),
            f"test sandbox unexpectedly carries gf180mcuD_cell_devices.binpb at {found!r}",
        )

    def test_non_noise_succeeds_and_noise_requires_cell_devices(self) -> None:
        bench = _bench()
        fixture_msg = fixture_proto(bench)
        (base,) = nominal.resolve(_GF)
        params = AmplifierOffsetParameters(inp=Net(name="inp"), held=Net(name="out"))
        requests = protocol_pb2.Requests(
            views={"bench": fixture_view(fixture_msg, _GF)},
            requests=[
                protocol_pb2.Request(
                    id="c",
                    parameters=pack(params),
                    fixture="bench",
                    plan=protocol_pb2.Plan(),
                )
            ],
        )

        # Non-Noise analyses (including Monte Carlo) succeed without cell_devices.
        for label, condition, sims in (
            ("op", base, (Simulation((Op(),)),)),
            ("dc", base, (Simulation((Dc("VIN", 0.0, 1.8, 0.1),)),)),
            ("ac", base, (Simulation((Ac(1.0, 1e6, 5),)),)),
            ("tran", base, (Simulation((Tran(1e-9, 1e-6),)),)),
            ("mc", replace(base, sample=1, mismatch=True), (Simulation((Op(),)),)),
        ):
            with self.subTest(case=label):
                compile_inputs = protocol_pb2.CompileInputs(
                    pdk=_GF.descriptor,
                    fixtures={"bench": fixture_msg},
                    calls=[
                        protocol_pb2.CompileCall(
                            id="c",
                            fixture="bench",
                            condition=condition_proto(condition),
                        )
                    ],
                )
                plans = program.respond(_FixedPlan(sims), requests)
                compiled = compile_rust.compile_responses(
                    compile_inputs, plans, pdk=_GF
                )
                self.assertEqual(len(compiled.responses), 1)
                self.assertEqual(compiled.responses[0].WhichOneof("outcome"), "planned")
                self.assertEqual(len(compiled.responses[0].planned.simulations), 1)

        # Noise with cell_devices=None fails loudly when cell_devices is missing.
        ci_noise = protocol_pb2.CompileInputs(
            pdk=_GF.descriptor,
            fixtures={"bench": fixture_msg},
            calls=[
                protocol_pb2.CompileCall(
                    id="c", fixture="bench", condition=condition_proto(base)
                )
            ],
        )
        plans_noise = program.respond(
            _FixedPlan((Simulation((Noise("out", "VIN", 10.0, 1e6, 10),)),)), requests
        )
        with self.assertRaisesRegex(
            FileNotFoundError, r"gf180mcuD.*not in the runfiles"
        ):
            compile_rust.compile_responses(ci_noise, plans_noise, pdk=_GF)

        # Noise with explicit cell_devices succeeds without any runfile.
        core = _GF.device_class("core")
        compiled_explicit = compile_rust.compile_responses(
            ci_noise,
            plans_noise,
            cell_devices={core.descriptor.nmos.cell: ("m_explicit",)},
            pdk=_GF,
        )
        self.assertEqual(
            compiled_explicit.responses[0].WhichOneof("outcome"), "planned"
        )
        self.assertIn(
            "onoise_total.m.xxm.xm1.m_explicit",
            compiled_explicit.responses[0].planned.simulations[0].request.deck,
        )


if __name__ == "__main__":
    unittest.main()
