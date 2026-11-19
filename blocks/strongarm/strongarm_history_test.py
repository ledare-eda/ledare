"""Measured SKY130 fs/27 C history regression for both StrongARM layouts.

At nominal VDD and CM=0.8 VDD, run [+10, x, x, -10, x, x] mV continuously,
for x=-0.25 and +0.25 mV. The prior 2 ns extraction retained the decisions
[+, +, +, -, -, -]. Each small input must now decide its own sign after
either history, at the target's BUILT clock and load. No clock/size override.

This guards this measured case, not universal reset or offset qualification.
Keep the full spec's threshold scan, PVT, timing, mismatch and gradient tests.
Internal-root reset residuals are diagnostics, not a new precision bound;
there is no assertion about zero-input polarity or sub-mV decision time.
"""

from __future__ import annotations

import unittest
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

import numpy as np

from blocks.strongarm import (
    strongarm_four_tracks_parameters,
    strongarm_parameters,
)
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import StrongArmBench, _read_cycles
from blocks.strongarm.strongarm_pb2 import Cycles, StrongArmRequirements
from ledare import analysis
from ledare.layout import extracted
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block
from ledare.signoff import report_files
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim.simulator import IntegrationMethod
from ledare.spec import preparation, preparation_pb2, runner
from ledare.spec.bench import (
    MeasurementCall,
    MeasurementData,
    Simulation,
    measurement,
    use,
)
from ledare.spec.conditions import Condition
from tools.python import sharded_unittest

_ROOTS = ("M1.d", "M10.d")
# Four sessions per test method (two signs, production and capture each),
# bounded individually so errors can be retained before Bazel's 300 s timeout.
_SESSION_TIMEOUT_S = 60


class _CaptureBench(StrongArmBench):
    """Test-local observation only; the production cycles request stays intact."""

    def _prepare_capture(
        self,
        differences: Sequence[float],
        common_mode: float,
        period: float,
        supply: float,
    ) -> Simulation:
        """The cycles' fixture and transient, saving the internal roots too;
        `period` and `supply` are the reader's alone."""
        return Simulation(
            self.clocked_testbench(differences, common_mode),
            self.condition,
            (self.transient(len(differences)),),
            probes=tuple(f"DUT.{net}" for net in _ROOTS),
        )

    @measurement(prepare=_prepare_capture, result=Cycles)
    def _capture(
        self: object,
        data: MeasurementData,
        differences: Sequence[float],
        common_mode: float,
        period: float,
        supply: float,
    ) -> Cycles:
        """The cycles of the transient that saves the internal roots too,
        as `cycles` reads them; the test reads the roots from its data."""
        return Cycles(cycles=_read_cycles(data, differences, period, supply))

    def capture(
        self, differences: Sequence[float], common_mode: float
    ) -> MeasurementCall[_CaptureBench, Cycles]:
        """`_capture` at `differences` about `common_mode`, of the bench's
        clock at its condition's supply, which it binds, as `cycles` does."""
        return _CaptureBench._capture.call(
            differences, common_mode, period=self.period, supply=self.condition.vdd
        )


def _load(
    variant: str, pdk: Pdk, directory: Path
) -> tuple[Block, StrongArmRequirements]:
    """Read production build outputs, with their own merged target values."""
    libraries = {
        "strongarm": strongarm_parameters,
        "strongarm_four_tracks": strongarm_four_tracks_parameters,
    }
    library = libraries[variant]
    parameters = library.parameters(pdk.name)
    requirements = library.requirements(pdk.name)
    prefix = f"_main/blocks/strongarm/{variant}_{pdk.name}"
    sources = {
        "layout.gds": report_files.runfile(prefix + ".gds"),
        "extracted.spice": report_files.runfile(prefix + "_extracted.spice"),
        "lvs.binpb": report_files.runfile(prefix + "_lvs_report.binpb"),
        "parameters.txtpb": library.parameters_file(pdk.name),
        "requirements.txtpb": library.requirements_file(pdk.name),
    }
    directory.mkdir()
    for name, source in sources.items():
        (directory / name).write_bytes(source.read_bytes())
    lvs = lvs_report_pb2.LvsReport.FromString((directory / "lvs.binpb").read_bytes())
    dut = extracted.from_files(
        strongarm(parameters, pdk),
        directory / "extracted.spice",
        directory / "layout.gds",
        lvs,
        pdk,
    )
    # Normal policy: SKY130 has native BSIM4 stress, so load() returns no
    # Ledare stress estimate and with_stress leaves its extracted SA/SB alone.
    # No stress-off edit, diagnostic netlist intervention or custom scale.
    dut = runner.with_stress(dut, pdk, stress_estimates.load(pdk))
    return dut, requirements


@contextmanager
def _retain_sessions(directory: Path) -> Iterator[None]:
    """Keep prepare()'s protocol files, including completed work on failure.

    Only redirect its working directory; call the real executor with its
    normal requests, solver, cache and timeout. Each test process is serial.
    """
    directory.mkdir()
    execute = preparation.local

    def retained(
        catalog: preparation.Catalog, temporary: Path, *, timeout: int = 3600
    ) -> tuple[preparation_pb2.Preparation, preparation.Results]:
        return execute(catalog, directory, timeout=timeout)

    with mock.patch.object(preparation, "local", side_effect=retained):
        yield


class HistoryTest(unittest.TestCase):
    def check_case(self, variant: str, steps: int, method: IntegrationMethod) -> None:
        output = report_files.undeclared_outputs() / self._testMethodName
        output.mkdir(parents=True)
        pdk = pdk_lib.load("sky130A")
        dut, required = _load(variant, pdk, output / "inputs")
        condition = Condition(pdk, corner="fs", temperature_c=27.0)
        bench = _CaptureBench(
            dut,
            condition,
            value_in(required.clock_period, "s"),
            value_in(required.load, "F"),
            max_step_s=value_in(required.clock_period, "s") / steps,
            method=method,
        )
        for small in (-0.25e-3, 0.25e-3):
            with self.subTest(x=small):
                differences = [10e-3, small, small, -10e-3, small, small]
                common_mode = 0.8 * condition.vdd
                cycles_call = bench.cycles(differences, common_mode)
                capture_call = bench.capture(differences, common_mode)
                case = output / ("negative" if small < 0 else "positive")
                case.mkdir()
                with _retain_sessions(case / "production"):
                    prepared = preparation.prepare(
                        use(bench, cycles_call), timeout=_SESSION_TIMEOUT_S
                    )
                cycles = cycles_call.read(prepared).cycles
                print(
                    f"{variant} {method} {steps} steps, x={small} V: {list(cycles)}",
                    flush=True,
                )
                with _retain_sessions(case / "capture"):
                    captured_bench = preparation.prepare(
                        use(bench, capture_call), timeout=_SESSION_TIMEOUT_S
                    )
                # Observe the internals in a separate save-list solve, checking
                # that saving them did not change the production classifications:
                # its cycles, and its transient, which the executor left on the
                # bench.
                captured = capture_call.read(captured_bench).cycles
                data = capture_call.data(captured_bench)
                ((native,),) = data.sessions
                roots = [native.v(net, inside=["DUT"]) for net in _ROOTS]
                for values in roots:
                    self.assertTrue(np.all(np.isfinite(values)))
                clock = next(
                    d.voltage_source.value.pulse
                    for d in bench.clocked_testbench(
                        differences, common_mode
                    ).module.netlist.devices
                    if d.name == "VCLK"
                )
                for index in (1, 4):
                    reset_at = clock.delay_s + index * clock.period_s - clock.rise_s
                    voltages = [
                        analysis.value_at(native.x, np.real(v), reset_at) for v in roots
                    ]
                    print(
                        f"{variant} {method} {steps} steps, x={small} V, cycle {index}: "
                        f"reset roots={voltages} V; differential={voltages[0] - voltages[1]} V",
                        flush=True,
                    )
                sign = 1 if small > 0 else -1
                expected = [1, sign, sign, -1, sign, sign]
                self.assertEqual(
                    [value_in(c.input_difference, "V") for c in cycles], differences
                )
                self.assertEqual([c.decision for c in cycles], expected)
                self.assertEqual([c.decision for c in captured], expected)

    def test_default_trapezoidal_800(self) -> None:
        self.check_case("strongarm", 800, "trapezoidal")

    def test_default_trapezoidal_1600(self) -> None:
        self.check_case("strongarm", 1600, "trapezoidal")

    def test_default_gear_1600(self) -> None:
        self.check_case("strongarm", 1600, "gear")

    def test_four_tracks_trapezoidal_800(self) -> None:
        self.check_case("strongarm_four_tracks", 800, "trapezoidal")

    def test_four_tracks_trapezoidal_1600(self) -> None:
        self.check_case("strongarm_four_tracks", 1600, "trapezoidal")

    def test_four_tracks_gear_1600(self) -> None:
        self.check_case("strongarm_four_tracks", 1600, "gear")


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
