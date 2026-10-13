"""Runs testbenches in ngspice.

A `Simulator` is bound to a PDK, a corner and a temperature. Benches get one
from the framework and use it to run analyses of testbench Blocks. Each call
runs one ngspice session, in which all requested analyses share the (for some
PDKs slow) loading of device models. Results are cached by the text of the
deck, so repeating a simulation is free.
"""

from __future__ import annotations

import hashlib
import subprocess
import tempfile
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
import numpy.typing as npt
from python.runfiles import runfiles

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.proto import circuit_pb2
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import netlister, rawfile

_NGSPICE = "_main/tools/ngspice/ngspice"


class SimulationError(RuntimeError):
    """ngspice failed, or an analysis did not produce results."""


@dataclass(frozen=True)
class Op:
    """DC operating point."""

    def command(self) -> str:
        return "op"

    plot_prefix = "operating point"


@dataclass(frozen=True)
class Dc:
    """DC sweep of a source's value. `source` is the source's name in the
    testbench, e.g. "VIN"."""

    source: str
    start: float
    stop: float
    step: float

    def command(self) -> str:
        return f"dc V{self.source} {self.start!r} {self.stop!r} {self.step!r}"

    plot_prefix = "dc transfer characteristic"


@dataclass(frozen=True)
class Ac:
    """Small-signal AC analysis, logarithmic in frequency."""

    start_hz: float
    stop_hz: float
    points_per_decade: int = 20

    def command(self) -> str:
        return f"ac dec {self.points_per_decade} {self.start_hz!r} {self.stop_hz!r}"

    plot_prefix = "ac analysis"


@dataclass(frozen=True)
class Tran:
    """Transient analysis. `max_step_s` limits the internal time step."""

    step_s: float
    stop_s: float
    max_step_s: float | None = None

    def command(self) -> str:
        command = f"tran {self.step_s!r} {self.stop_s!r}"
        if self.max_step_s is not None:
            command += f" 0 {self.max_step_s!r}"
        return command

    plot_prefix = "transient analysis"


Analysis = Op | Dc | Ac | Tran


@dataclass(frozen=True)
class Result:
    """The vectors of one analysis.

    Nets are those of the testbench's top module; nets inside instances are
    given with the path of instance names, e.g. `v("MP.d", inside=["DUT"])`.
    Currents are of voltage sources, by their name in the testbench.
    """

    analysis: Analysis
    plot: rawfile.Plot = field(repr=False)

    @property
    def x(self) -> npt.NDArray[np.float64]:
        """The swept variable: time, frequency or the DC sweep value."""
        name = self.plot.variables[0]
        return np.real(self.plot.vectors[name]).astype(np.float64)

    def _vector(
        self, name: str
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        vector = self.plot.vectors.get(name.lower())
        if vector is None:
            known = ", ".join(sorted(self.plot.vectors))
            raise KeyError(f"no vector {name!r} in the results (they have: {known})")
        return vector

    def v(
        self, net: str, inside: Sequence[str] = ()
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The voltage of a net. Complex for AC analyses."""
        if net == "gnd" and not inside:
            return np.zeros(len(self.plot.vectors[self.plot.variables[0]]))
        name = ".".join([f"x{instance}" for instance in inside] + [net])
        return self._vector(f"v({name})")

    def i(self, source: str) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The current through voltage source `source`, from p through the
        source to n."""
        return self._vector(f"i(v{source})")

    def scalar_v(self, net: str, inside: Sequence[str] = ()) -> float:
        """The voltage of a net in an operating point analysis."""
        return float(np.real(self.v(net, inside))[0])

    def scalar_i(self, source: str) -> float:
        """The current through a source in an operating point analysis."""
        return float(np.real(self.i(source))[0])


def _ngspice() -> tuple[str, dict[str, str]]:
    files = runfiles.Create()
    path = files.Rlocation(_NGSPICE) if files is not None else None
    if files is None or path is None or not Path(path).exists():
        raise SimulationError(
            "ngspice is not in the runfiles; depend on //tools/ngspice"
        )
    return path, files.EnvVars()


_cache: dict[str, list[rawfile.Plot]] = {}


@dataclass(frozen=True)
class Simulator:
    """Runs analyses at one corner and temperature of a PDK."""

    pdk: pdk_lib.Pdk | None
    corner: str = "tt"
    temperature_c: float = 27.0
    # Extra .param lines, e.g. to turn on Monte Carlo variation.
    params: tuple[tuple[str, str], ...] = ()
    # Seed of ngspice's random numbers (Monte Carlo); 0 for ngspice's default.
    seed: int = 0

    def deck(self, bench: Block, analyses: Sequence[Analysis], directory: Path) -> str:
        """The full ngspice deck, writing analysis i to directory/<i>.raw."""
        lines = [f"* ledare testbench {bench.name}"]
        if self.seed:
            # Set in .spiceinit; here so that the cache key depends on it.
            lines.append(f"* random seed {self.seed}")
        if self.pdk is not None:
            root = pdk_lib.root(self.pdk)
            simulation = self.pdk.descriptor.simulation
            for include in simulation.includes:
                lines.append(f'.include "{root / include}"')
            corner = next(
                (c for c in simulation.corners if c.name == self.corner), None
            )
            if corner is None:
                raise SimulationError(f"{self.pdk.name} has no corner {self.corner!r}")
            for section in [*simulation.always, *corner.libs]:
                lines.append(f'.lib "{root / section.file}" {section.section}')
        for name, value in self.params:
            lines.append(f".param {name}={value}")
        lines.append(f".temp {self.temperature_c!r}")
        lines.append("")
        descriptor = self.pdk.descriptor if self.pdk is not None else None
        lines.append(netlister.circuit(bench.package, descriptor))
        lines.append(".control")
        lines.append("set filetype=binary")
        for index, analysis in enumerate(analyses):
            lines.append(analysis.command())
            lines.append(f"write {directory / f'{index}.raw'} all")
        lines.append(".endc")
        lines.append(".end")
        return "\n".join(lines) + "\n"

    def run(self, bench: Block, analyses: Sequence[Analysis]) -> list[Result]:
        """Runs `analyses` of testbench `bench`, in one ngspice session."""
        if bench.module.kind != circuit_pb2.Module.TESTBENCH:
            raise SimulationError(f"{bench.name} is not a testbench")
        # The deck names its output files; hash a version with a fixed
        # directory so that the cache key does not depend on it.
        key = hashlib.sha256(
            self.deck(bench, analyses, Path("/out")).encode()
        ).hexdigest()
        plots = _cache.get(key)
        if plots is None:
            plots = self._simulate(bench, analyses)
            _cache[key] = plots
        return [Result(analysis, plot) for analysis, plot in zip(analyses, plots)]

    def _simulate(
        self, bench: Block, analyses: Sequence[Analysis]
    ) -> list[rawfile.Plot]:
        ngspice, environment = _ngspice()
        with tempfile.TemporaryDirectory(prefix="ledare-sim-") as temporary:
            directory = Path(temporary)
            deck = directory / "deck.cir"
            deck.write_text(self.deck(bench, analyses, directory))
            # ngspice reads .spiceinit from the working directory, or else
            # from HOME, which points here so the user's own is never read.
            spiceinit = list(
                self.pdk.descriptor.simulation.spiceinit if self.pdk else []
            )
            if self.seed:
                spiceinit.append(f"set rndseed={self.seed}")
            (directory / ".spiceinit").write_text(
                "".join(f"{line}\n" for line in spiceinit)
            )
            completed = subprocess.run(
                [ngspice, "-b", str(deck)],
                cwd=directory,
                env={**environment, "HOME": str(directory)},
                capture_output=True,
                text=True,
                check=False,
            )
            log = completed.stdout + completed.stderr
            if completed.returncode != 0:
                raise SimulationError(f"ngspice failed:\n{_tail(log)}")
            plots: list[rawfile.Plot] = []
            for index, analysis in enumerate(analyses):
                path = directory / f"{index}.raw"
                if not path.exists():
                    raise SimulationError(
                        f"{analysis} produced no results:\n{_tail(log)}"
                    )
                found = rawfile.read(path.read_bytes())
                # After a failed analysis ngspice writes the previous plot, so
                # check that each file holds the analysis it should.
                if len(found) != 1 or not found[0].name.lower().startswith(
                    analysis.plot_prefix
                ):
                    raise SimulationError(f"{analysis} failed:\n{_tail(log)}")
                plots.append(found[0])
            return plots

    def op(self, bench: Block) -> Result:
        return self.run(bench, [Op()])[0]

    def dc(
        self, bench: Block, source: str, start: float, stop: float, step: float
    ) -> Result:
        return self.run(bench, [Dc(source, start, stop, step)])[0]

    def ac(
        self, bench: Block, start_hz: float, stop_hz: float, points_per_decade: int = 20
    ) -> Result:
        return self.run(bench, [Ac(start_hz, stop_hz, points_per_decade)])[0]

    def tran(
        self,
        bench: Block,
        step_s: float,
        stop_s: float,
        max_step_s: float | None = None,
    ) -> Result:
        return self.run(bench, [Tran(step_s, stop_s, max_step_s)])[0]


def _tail(log: str, lines: int = 30) -> str:
    return "\n".join(log.splitlines()[-lines:])
