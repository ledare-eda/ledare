# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Round-trip smoke tests for the step-6 Python protobuf bindings."""

from __future__ import annotations

import unittest

from ledare.quantity import quantity_pb2
from ledare.sim import index_pb2, kept_pb2, result_pb2, simulations_pb2, vector_pb2
from ledare.sim.compile import compile_pb2
from ledare.toolbox.ngspice import request_pb2


class Step6ProtoTest(unittest.TestCase):
    def test_round_trip_all_new_step6_protos(self) -> None:
        vec = vector_pb2.Vector(
            quantity="voltage",
            path=["DUT", "XX1.mid"],
            kind="voltage",
            unit="V",
        )
        self.assertEqual(vector_pb2.Vector.FromString(vec.SerializeToString()), vec)

        kept = kept_pb2.Kept(device=["METERED3"], quantity="channel_current")
        self.assertEqual(kept_pb2.Kept.FromString(kept.SerializeToString()), kept)

        stage = simulations_pb2.StageSimulations(
            fixtures=[compile_pb2.Fixture()],
            simulations=[
                simulations_pb2.StageSimulation(
                    invocation="op",
                    position=0,
                    fixture=0,
                    condition=compile_pb2.Condition(corner="tt", passive_corner="tt"),
                    simulation=compile_pb2.Simulation(
                        analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
                    ),
                    estimates=[0],
                )
            ],
            estimates=[
                simulations_pb2.TakenEstimate(
                    name="cap_mismatch",
                    declined=False,
                    figure=quantity_pb2.Quantity(value=1.0, unit="%*um"),
                )
            ],
        )
        self.assertEqual(
            simulations_pb2.StageSimulations.FromString(stage.SerializeToString()),
            stage,
        )

        device = result_pb2.Device(
            card=["DUT", "M1"],
            piece="",
            kind="BSIM4v5",
            model="nfet_03v3",
            values=[
                result_pb2.DeviceValue(quantity="id", value=1e-5),
                result_pb2.DeviceValue(quantity="vth"),
            ],
        )
        setattr(device, "class", "mosfet")
        devices = result_pb2.Devices(name="0_devices", solved=True, devices=[device])
        decoded_devices = result_pb2.Devices.FromString(devices.SerializeToString())
        self.assertEqual(decoded_devices, devices)
        self.assertEqual(getattr(decoded_devices.devices[0], "class"), "mosfet")
        self.assertTrue(decoded_devices.devices[0].values[0].HasField("value"))
        self.assertFalse(decoded_devices.devices[0].values[1].HasField("value"))

        record = result_pb2.Record(
            name="read_back_0",
            counts=[result_pb2.Count(name="instances", count=2)],
            values=[
                result_pb2.Values(
                    name="scale",
                    values=[quantity_pb2.Quantity(value=1.0, unit="1")],
                )
            ],
        )
        compiled = index_pb2.Compiled(
            stage=0,
            members=[
                index_pb2.Member(
                    key="a" * 64,
                    set="ordinary",
                    stage=0,
                    session="b" * 64,
                    seeds=[0],
                    netlisted=record,
                    whole=index_pb2.Covered(record="read_back", seed=0, shared=True),
                    records=[
                        index_pb2.Covered(record="read_back_0", seed=0, shared=False)
                    ],
                )
            ],
            simulations=[
                index_pb2.Located(
                    member=0,
                    seed=0,
                    outputs=index_pb2.Outputs(
                        analyses=["0_0.arrow"],
                        noise_totals=[""],
                        capture="0_op.arrow",
                        devices="0_devices",
                    ),
                    bindings=0,
                )
            ],
            bindings=[
                index_pb2.Bindings(
                    probes=[
                        index_pb2.Bound(name=["DUT.X1.mid"], path=["DUT", "XX1.mid"])
                    ],
                    kept=[index_pb2.Vectors(vectors=[vec])],
                )
            ],
        )
        self.assertEqual(
            index_pb2.Compiled.FromString(compiled.SerializeToString()),
            compiled,
        )

        listed = request_pb2.ListedDevice(
            ngspice="m.xdut.xm1.m0",
            card=["DUT", "M1"],
            piece="",
        )
        setattr(listed, "class", "mosfet")
        req = request_pb2.SessionRequest(
            deck="* deck\n.end\n",
            outputs=[
                request_pb2.Output(
                    name="0_0.raw",
                    kind=request_pb2.Output.PLOT,
                    plot_prefix="operating point",
                    role="op",
                    table=0,
                    result="0_0.arrow",
                )
            ],
            tables=[
                request_pb2.Table(
                    vectors=[request_pb2.Named(ngspice="v(xdut.xx1.mid)", vector=vec)]
                )
            ],
            devices=[listed],
            read_back=request_pb2.ReadBack(
                scales=[1.0],
                cells=[
                    request_pb2.Coefficients(
                        cell="nfet_03v3",
                        kvth0=9.8e-9,
                        ku0=-2.7e-8,
                        wkvth0=2.0e-7,
                        wku0=0.0,
                        reference=4.4e-7,
                    )
                ],
                mosfets=1,
                fingers=1,
                whole="read_back",
            ),
        )
        decoded_req = request_pb2.SessionRequest.FromString(req.SerializeToString())
        self.assertEqual(decoded_req, req)
        self.assertEqual(getattr(decoded_req.devices[0], "class"), "mosfet")


if __name__ == "__main__":
    unittest.main()
