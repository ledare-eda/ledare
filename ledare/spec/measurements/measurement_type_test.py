# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's roles are its parameters' fields of the roles' messages, a fixture
view gives what a role binds only of the role's kind, and `Result` requires a
ground net and returns read-only arrays lazily, and the loop gain at a break
that a result carries by its values, compared bit for bit."""

from __future__ import annotations

import math
import unittest
from typing import Any, cast

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
)
from ledare.spec.measurements.library.broken_loop_gain_pb2 import (
    BrokenLoopGainParameters,
)
from ledare.spec.measurements.library.differential_low_pass_response_pb2 import (
    DifferentialLowPassResponseParameters,
)
from ledare.spec.measurements.library.input_recovery_pb2 import InputRecoveryParameters
from ledare.spec.measurements.library.logic_transfer_pb2 import LogicTransferParameters
from ledare.spec.measurements.library.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.library.low_pass_response_pb2 import (
    LowPassResponseParameters,
)
from ledare.spec.measurements.library.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
)
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
)
from ledare.spec.measurements.library.propagation_delay_pb2 import (
    PropagationDelayParameters,
)
from ledare.spec.measurements.library.swept_offset_pb2 import SweptOffsetParameters
from ledare.spec.measurements.measurement_type import (
    Fixture,
    IntegrationMethod,
    Noise,
    Op,
    ProbedNet,
    Result,
    Role,
    RoleError,
    Tran,
    bound_roles,
    drive,
    roles,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source, Terminal
from ledare.spec.measurements.testing import testing


def _fixture() -> Fixture:
    return Fixture(
        protocol_pb2.FixtureView(
            nets=["gnd", "inp", "out"],
            ground="gnd",
            sources=[
                protocol_pb2.Source(
                    name="VIN",
                    p="inp",
                    n="gnd",
                    value=circuit_pb2.SourceValue(dc=1.0, ac_magnitude=1.0),
                )
            ],
            probes=[
                protocol_pb2.Probe(path="DUT/tail", inside=["DUT"], net="tail"),
            ],
        )
    )


class RolesTest(unittest.TestCase):
    def test_the_roles_are_the_fields_of_the_roles_messages(self) -> None:
        self.assertEqual(Role.NET.value, "ledare.Net")
        self.assertEqual(Role.SOURCE.value, "ledare.Source")
        self.assertEqual(Role.PROBE.value, "ledare.Probe")
        self.assertEqual(Role.TERMINAL.value, "ledare.Terminal")
        self.assertEqual(
            roles(BrokenLoopGainParameters), {"broken_at": (Role.TERMINAL, False)}
        )
        for parameters in (
            OpenLoopResponseParameters,
            LoopGainParameters,
            LowPassResponseParameters,
        ):
            self.assertEqual(
                roles(parameters),
                {"output": (Role.NET, False), "source": (Role.SOURCE, False)},
            )
        self.assertEqual(
            roles(OperatingPointParameters),
            {
                "voltages": (Role.NET, True),
                "currents": (Role.SOURCE, True),
                "probes": (Role.PROBE, True),
            },
        )
        pair = {
            "positive_output": (Role.NET, False),
            "negative_output": (Role.NET, False),
        }
        self.assertEqual(
            roles(DifferentialLowPassResponseParameters),
            pair
            | {
                "positive_source": (Role.SOURCE, False),
                "negative_source": (Role.SOURCE, False),
            },
        )
        self.assertEqual(
            roles(SweptOffsetParameters), {"source": (Role.SOURCE, False)} | pair
        )
        self.assertEqual(
            roles(LogicTransferParameters),
            {"source": (Role.SOURCE, False), "output": (Role.NET, False)},
        )
        self.assertEqual(
            roles(PropagationDelayParameters),
            {"input": (Role.NET, False), "output": (Role.NET, False)},
        )
        self.assertEqual(
            roles(InputRecoveryParameters),
            {
                "positive_source": (Role.SOURCE, False),
                "negative_source": (Role.SOURCE, False),
            }
            | pair
            | {"nodes": (Role.NET, True), "probes": (Role.PROBE, True)},
        )

    def test_a_role_binds_what_the_fixture_has_of_its_kind(self) -> None:
        fixture = _fixture()
        self.assertEqual(fixture.ground, "gnd")
        self.assertEqual(fixture.net(Net(name="out")), "out")
        source = fixture.source(Source(name="VIN"))
        self.assertEqual((source.name, source.p, source.n), ("VIN", "inp", "gnd"))
        self.assertEqual((source.value.dc, source.value.ac_magnitude), (1.0, 1.0))
        # Mutating the returned SourceValue copy does not affect the fixture.
        source.value.dc = 99.0
        self.assertEqual(fixture.source(Source(name="VIN")).value.dc, 1.0)
        self.assertEqual(
            fixture.probe(Probe(name="DUT/tail")),
            ProbedNet(inside=("DUT",), net="tail"),
        )
        with self.assertRaisesRegex(RoleError, "has no net 'mid'"):
            fixture.net(Net(name="mid"))
        with self.assertRaisesRegex(RoleError, "has no voltage source 'VDD'"):
            fixture.source(Source(name="VDD"))
        with self.assertRaisesRegex(RoleError, "has no voltage source 'IB'"):
            fixture.source(Source(name="IB"))
        with self.assertRaisesRegex(RoleError, "has no resolved probe 'DUT/mid'"):
            fixture.probe(Probe(name="DUT/mid"))
        with self.assertRaisesRegex(RoleError, "isn't a path of an instance"):
            fixture.probe(Probe(name="mid"))
        # A terminal's path is the runner's to resolve, of the block's
        # schematic, which the view doesn't hold; the view refuses a path
        # that names no device's terminal at all.
        for path in ("DUT/M11.g", "DUT/X1/M3.d", "DUT/M1.d"):
            self.assertEqual(fixture.terminal(Terminal(name=path)), path)
        for path in ("M11.g", "DUT/M11", "DUT/.g", "DUT/M11.", "/M11.g", "DUT//M1.g"):
            with self.subTest(path=path):
                with self.assertRaisesRegex(
                    RoleError, "isn't a path of an instance and a device's terminal"
                ):
                    fixture.terminal(Terminal(name=path))

    def test_every_role_is_bound(self) -> None:
        fixture = _fixture()
        self.assertEqual(
            bound_roles(
                OperatingPointParameters(
                    voltages=[Net(name="inp"), Net(name="out")],
                    currents=[Source(name="VIN")],
                    probes=[Probe(name="DUT/tail")],
                ),
                fixture,
            ),
            {
                "voltages": ("inp", "out"),
                "currents": ("VIN",),
                "probes": ("DUT/tail",),
            },
        )
        # A repeated role may bind nothing; a singular one must bind.
        self.assertEqual(
            bound_roles(OperatingPointParameters(), fixture),
            {"voltages": (), "currents": (), "probes": ()},
        )
        with self.assertRaisesRegex(RoleError, "the role held is unbound"):
            bound_roles(AmplifierOffsetParameters(inp=Net(name="inp")), fixture)
        with self.assertRaisesRegex(
            RoleError, "the role currents: .* has no voltage source 'R1'"
        ):
            bound_roles(OperatingPointParameters(currents=[Source(name="R1")]), fixture)
        self.assertEqual(
            bound_roles(
                BrokenLoopGainParameters(broken_at=Terminal(name="DUT/M11.g")), fixture
            ),
            {"broken_at": ("DUT/M11.g",)},
        )
        with self.assertRaisesRegex(RoleError, "the role broken_at is unbound"):
            bound_roles(BrokenLoopGainParameters(), fixture)
        with self.assertRaisesRegex(RoleError, "the role broken_at: the terminal"):
            bound_roles(
                BrokenLoopGainParameters(broken_at=Terminal(name="DUT/tail")), fixture
            )

    def test_api_op_takes_no_sources_and_drive_builds_source_value(self) -> None:
        self.assertEqual(Op(), Op())
        with self.assertRaises(TypeError):
            cast(Any, Op)(sources={"VIN": 1.0})
        pwl = drive(
            Source(name="VIN"), 0.5, ac=1.0, transient=[(0.0, 0.0), (1e-9, 1.0)]
        )
        self.assertEqual(pwl.source, "VIN")
        self.assertEqual((pwl.value.dc, pwl.value.ac_magnitude), (0.5, 1.0))
        self.assertEqual(
            [(pt.time_s, pt.value) for pt in pwl.value.pwl.points],
            [(0.0, 0.0), (1e-9, 1.0)],
        )

    def test_result_requires_ground(self) -> None:
        no_ground = testing.analysis_result(ground="gnd", sweep=[0.0])
        no_ground.ground = ""
        with self.assertRaisesRegex(ValueError, "names no ground"):
            Result(no_ground, plots=testing.plot_reader())
        result = Result(
            testing.analysis_result(
                ground="vss",
                sweep=[0.0, 1.0],
                voltages={"out": [0.2, 0.8]},
            ),
            plots=testing.plot_reader(),
        )
        self.assertEqual(result.v("vss").tolist(), [0.0, 0.0])
        self.assertFalse(result.v("vss").flags.writeable)
        self.assertEqual(result.scalar_v("out"), 0.2)


class BrokenTest(unittest.TestCase):
    """The loop gain at a break, which a result carries by its values beside
    its plot's sweep (`AnalysisResult.broken`)."""

    @staticmethod
    def _broken(
        real: list[float], imaginary: list[float]
    ) -> protocol_pb2.AnalysisResult:
        found = testing.analysis_result(
            ground="gnd", sweep=[1.0, 10.0][: len(real)], kind="ac"
        )
        found.broken.real.extend(real)
        found.broken.imaginary.extend(imaginary)
        return found

    def test_a_result_reads_its_loop_gain_by_its_values(self) -> None:
        result = Result(
            self._broken([700.0, -0.5], [-0.25, 3.0]), plots=testing.plot_reader()
        )
        self.assertEqual(result.x.tolist(), [1.0, 10.0])
        self.assertEqual(result.broken.tolist(), [700 - 0.25j, -0.5 + 3j])
        self.assertEqual(result.broken.dtype, np.complex128)
        self.assertFalse(result.broken.flags.writeable)
        self.assertIs(result.broken, result.broken)
        plain = Result(
            testing.analysis_result(ground="gnd", sweep=[1.0, 10.0], kind="ac"),
            plots=testing.plot_reader(),
        )
        with self.assertRaisesRegex(KeyError, "its simulation breaks no loop"):
            plain.broken

    def test_a_loop_gain_of_other_points_than_its_plot_s_is_refused(self) -> None:
        for real, imaginary in (([1.0], [0.0]), ([1.0, 2.0], [0.0]), ([], [])):
            with self.subTest(real=real, imaginary=imaginary):
                found = testing.analysis_result(
                    ground="gnd", sweep=[1.0, 10.0], kind="ac"
                )
                found.broken.real.extend(real)
                found.broken.imaginary.extend(imaginary)
                with self.assertRaisesRegex(
                    ValueError,
                    f"loop gain at a break has {len(real)} real parts and "
                    f"{len(imaginary)} imaginary ones, where its plot has 2 points",
                ):
                    Result(found, plots=testing.plot_reader())

    def test_loop_gains_are_equal_bit_for_bit(self) -> None:
        """As a plot's values are compared: NaNs of the same bits equal, and
        zeros of other signs not, whether the messages are alike or not."""
        reader = testing.plot_reader()
        message = self._broken([math.nan, 0.0], [1.0, 2.0])
        self.assertEqual(Result(message, plots=reader), Result(message, plots=reader))
        signed = protocol_pb2.AnalysisResult()
        signed.CopyFrom(message)
        signed.broken.real[1] = -0.0
        self.assertNotEqual(Result(message, plots=reader), Result(signed, plots=reader))
        other = protocol_pb2.AnalysisResult()
        other.CopyFrom(message)
        other.broken.imaginary[0] = 1.5
        self.assertNotEqual(Result(message, plots=reader), Result(other, plots=reader))
        unbroken = protocol_pb2.AnalysisResult()
        unbroken.CopyFrom(message)
        unbroken.ClearField("broken")
        self.assertNotEqual(
            Result(message, plots=reader), Result(unbroken, plots=reader)
        )


class AnalysesTest(unittest.TestCase):
    """The API's analyses refuse what ngspice would read otherwise, or
    can't read, before anything simulates them, as ledare/sim/simulator.py's
    did (its simulator_test.py, until step 8 of proposals/done/measurement_api.md
    deleted it)."""

    def test_a_noise_analysis_refuses_names_and_frequencies_out_of_its_reach(
        self,
    ) -> None:
        for output in ("", "9out", "out)\nquit", "out;quit", "out in", 1, None):
            with self.subTest(output=output):
                with self.assertRaisesRegex(ValueError, "output net name"):
                    Noise(cast(str, output), "VIN", 1.0, 1e6)
        for source in ("", "9VIN", "VIN\nquit", "VIN;quit", "DUT.VIN", "VIN dc", 1):
            with self.subTest(source=source):
                with self.assertRaisesRegex(ValueError, "source name"):
                    Noise("out", cast(str, source), 1.0, 1e6)
        for start, stop in (
            (0.0, 1e6),
            (-1.0, 1e6),
            (1e-200, 1e6),
            (1e307, 1e308),
            (float("nan"), 1e6),
            (float("inf"), 1e6),
            (1.0, float("inf")),
            (True, 1e6),
            ("1", 1e6),
            (1.0, None),
            (1 << 4096, 1e6),
        ):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(ValueError, "positive finite real"):
                    Noise("out", "VIN", cast(float, start), cast(float, stop))
        one_ulp = math.nextafter(1.0, math.inf)
        for start, stop in (
            (1e6, 1.0),
            (1.0, 1.0),
            (1.0, one_ulp),
            # 4 ULPs in Python, which ngspice's decimal parser rounds to 3 ULPs.
            (3.0, 3.0000000000000018),
        ):
            with self.subTest(equal_or_reversed=(start, stop)):
                with self.assertRaisesRegex(ValueError, "must exceed start_hz"):
                    Noise("out", "VIN", start, stop)
        # The narrowest span accepted (decks_ngspice_test.py simulates it).
        Noise("out", "VIN", 3.0, 3.0 * (1.0 + 1e-12), 1)
        for points in (0, -5, True, 1.5, "10", 1 << 31):
            with self.subTest(points=points):
                with self.assertRaisesRegex(
                    ValueError, "positive integer|between 1 and"
                ):
                    Noise("out", "VIN", 1.0, 1e6, cast(int, points))

    def test_a_transient_takes_the_trapezoidal_rule_or_gear(self) -> None:
        self.assertEqual(Tran(0.1, 1.0).method, "trapezoidal")
        self.assertEqual(Tran(0.1, 1.0, method="gear").method, "gear")
        for method in ("trap", "euler", "gear\nquit", "", None, 1):
            with self.subTest(method=method):
                with self.assertRaisesRegex(ValueError, "integration method"):
                    Tran(0.1, 1.0, method=cast(IntegrationMethod, method))


if __name__ == "__main__":
    unittest.main()
