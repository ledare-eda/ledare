"""The checks that read the OTA's DC states and activities, held to read its
spec of data's as they read the Python spec's (proposals/measurements.md,
step 5, MR (d); decisions/specs.md, "The checks read a spec of data's DC
states and activities through a spec's class that Python makes of it,
...").

Of ota, ota_fast and ota_low_offset on both PDKs, the spec's class that
ledare/spec/data_spec.py makes of ota.spec or ota_low_offset.spec, which a
check's program imports by its reference, `ledare.spec.data_spec:<its
file>` (`spec_data`), as it imports a Python spec's class, beside
the Python spec's, OtaSpec or OtaLowOffsetSpec, each of the same block,
parameters and requirements:

- it declares the same hooks, typical and steered alike, and the same
  reasons;
- each hook's testbench is the Python's, its package and what its block
  carries, at every condition at which a check reads it: the
  electromigration check's pool's, and the nominal one, at which the
  symmetry and children tests read it;
- each check that plans from a hook plans the same first stage: the
  electromigration check's pool, its activities' channels and the symmetry
  check's calibration, each invocation by its id and each simulation's
  request to the byte, of its testbench, condition, analyses and probes;
- each check's report, read in process from the Python check's own pool,
  is the Python check's report to the byte: the electromigration check's,
  the symmetry check's and every check that reads the electromigration
  check's pool, the voltage and hot-carrier checks among them; and the
  children test's benches of the hooks, and what it finds of them, are the
  Python's.

A report is read from the Python check's results, so that it holds what
the checks make of a spec of data's hooks to what they make of the Python
spec's; that those results are the ones that the spec of data's
simulations would give, the comparison of the first stages' requests
holds. A plan's identity names its spec's class (ledare/spec/preparation.py,
`_configuration`), which a spec of data's isn't, so the test reads a pool
with the identity of the spec of data's catalog, after holding the rest of
the plan to it, its invocations and their first stages. And it holds the
comparisons of the testbenches and the plans to fail where a hook differs:
a spec of data whose follower's input is at a third of the supply.
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from functools import cache
from pathlib import Path
from types import ModuleType
from typing import Any

from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.ota.ota import ota
from blocks.ota.ota_low_offset_spec import OtaLowOffsetSpec
from blocks.ota.ota_spec import OtaSpec
from ledare import child as child_lib
from ledare import children, parameters
from ledare import requirements as requirements_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import channels, narrow_poly_main, pool
from ledare.signoff.diode_bias import diode_bias_main
from ledare.signoff.electromigration import main as electromigration_main
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.simulation import (
    catalog,
    conditions_of,
    prepared,
    uncovered,
)
from ledare.signoff.high_voltage_wells import high_voltage_wells_main
from ledare.signoff.hot_carriers import hot_carriers_main
from ledare.signoff.poly_currents import poly_currents_main
from ledare.signoff.resistor_currents import (
    preferred_resistor_currents_main,
    resistor_currents_main,
)
from ledare.signoff.symmetry import calibration, mirror
from ledare.signoff.symmetry.check import symmetry_report
from ledare.signoff.voltages import voltages_main
from ledare.spec import preparation, preparation_pb2
from ledare.spec.bench import Simulation, Step
from ledare.spec.conditions import Condition, nominal
from ledare.spec.data_spec import Files, spec_class
from ledare.spec.measurements.protocol import fixture_proto
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
    parameters_type,
    requirements_type,
)

_BLOCKS: dict[str, tuple[type[Spec[Any, Any]], str, str]] = {
    "ota": (OtaSpec, "ota.spec", "blocks.ota.OtaRequirements"),
    "ota_fast": (OtaSpec, "ota.spec", "blocks.ota.OtaRequirements"),
    "ota_low_offset": (
        OtaLowOffsetSpec,
        "ota_low_offset.spec",
        "blocks.ota.OtaLowOffsetRequirements",
    ),
}
_PDKS = ("gf180mcuD", "sky130A")

# The checks that read the electromigration check's pool through
# `pool.main`, by their keys, each its program's module, whose `measure` a
# report action calls.
_POOL_READERS: dict[str, ModuleType] = {
    "diode_bias": diode_bias_main,
    "high_voltage_wells": high_voltage_wells_main,
    "narrow_poly": narrow_poly_main,
    "poly_currents": poly_currents_main,
    "preferred_resistor_currents": preferred_resistor_currents_main,
    "resistor_currents": resistor_currents_main,
    "voltages": voltages_main,
}

# The measurement types that the bench instantiates, by their names, and
# their descriptions' paths in the runfiles.
_TYPES = {
    "amplifier_offset": "_main/ledare/spec/measurements/amplifier_offset_description.binpb",
    "amplifier_swing": "_main/blocks/ota/amplifier_swing_description.binpb",
    "open_loop_response": "_main/ledare/spec/measurements/open_loop_response_description.binpb",
    "operating_point": "_main/ledare/spec/measurements/operating_point_description.binpb",
}


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _file(name: str) -> Path:
    """The OTA's package's file `name` in the runfiles."""
    return _runfile(f"_main/blocks/ota/{name}")


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


def _files(spec: str, bench: Path | None = None) -> Files:
    """The spec of data `spec` of the OTA's bench, or of `bench`."""
    block = next(found for found in _BLOCKS.values() if found[1] == spec)
    return Files(
        bench=bench or _file("ota.bench"),
        spec=_file(spec),
        descriptors=_file("ota_format_descriptors.binpb"),
        types={name: _runfile(path) for name, path in _TYPES.items()},
        parameters_type="blocks.ota.OtaParameters",
        requirements_type=block[2],
    )


@cache
def _data_class(spec: str) -> type[Spec[Any, Any]]:
    """The class of the spec of data `spec`, by its reference, which a
    check's program imports as it imports a Python spec's class: of its
    file, `spec_data`'s, in the runfiles."""
    reference = f"ledare.spec.data_spec:_main/blocks/ota/{spec.removesuffix('.spec')}_data_spec.binpb"
    found = pool._import(reference)
    assert isinstance(found, type) and issubclass(found, Spec)
    return found


@dataclass(frozen=True)
class _Pool:
    """A pool of a Python check: its last merged plan and its results."""

    planned: preparation_pb2.Preparation
    results: preparation.Results

    @staticmethod
    def of(name: str) -> _Pool:
        directory = _file(name)
        stages = sorted(
            int(path.stem.removeprefix("stage_"))
            for path in directory.iterdir()
            if path.name.startswith("stage_")
            and path.suffix == ".binpb"
            and path.stem.removeprefix("stage_").isdigit()
        )
        planned = preparation_pb2.Preparation.FromString(
            (directory / f"stage_{stages[-1]}.binpb").read_bytes()
        )

        def directories(kind: str) -> list[Path]:
            return sorted(
                (
                    path
                    for path in directory.iterdir()
                    if path.is_dir()
                    and path.name.startswith(f"{kind}_")
                    and path.name.removeprefix(f"{kind}_").isdigit()
                ),
                key=lambda path: int(path.name.removeprefix(f"{kind}_")),
            )

        results = preparation.Results(
            directories("results"), directories("mismatch_results"), planned.combined
        )
        return _Pool(planned, results)

    def as_of(self, identity: str) -> pool.Simulations:
        """The pool, its plan of the identity `identity`, a spec of data's
        catalog's: what a plan's identity names of its spec's class aside,
        the plan that the Python check made."""
        planned = preparation_pb2.Preparation()
        planned.CopyFrom(self.planned)
        planned.identity = identity
        return pool.Simulations(planned, self.results)


@dataclass(frozen=True)
class _Checked:
    """One block on one PDK, as its checks measure it: its specs, Python's
    and of data, of its schematic, parameters and requirements; the circuit
    and the cells that its layout action drew; and its extracted netlist."""

    block: str
    pdk: pdk_lib.Pdk
    python: Spec[Any, Any]
    data: Spec[Any, Any]
    package: circuit_pb2.Package
    cell: Cell
    spice: str

    @property
    def target(self) -> str:
        return f"//blocks/ota:{self.block}"

    def name(self, suffix: str) -> str:
        return f"{self.block}_{self.pdk.name}_{suffix}"


@cache
def _checked(block: str, pdk_name: str, bench: Path | None = None) -> _Checked:
    pdk = pdk_lib.load(pdk_name)
    python_class, spec, _ = _BLOCKS[block]
    data_class = _data_class(spec) if bench is None else spec_class(_files(spec, bench))
    parameters_file = _file(f"{block}_{pdk_name}_parameters.txtpb")
    params = parameters.parse(
        parameters_file.read_text(), ota.parameters_type, str(parameters_file)
    )
    schematic = ota(params, pdk)
    requirements = requirements_lib.read(
        python_class,
        _file(f"{block}_{pdk_name}_requirements.txtpb"),
        f"{block} on {pdk_name}",
    )
    package = circuit_pb2.Package.FromString(
        _file(f"{block}_{pdk_name}_circuit.binpb").read_bytes()
    )
    library = cell_pb2.Library.FromString(
        _file(f"{block}_{pdk_name}_cells.binpb").read_bytes()
    )
    return _Checked(
        block=block,
        pdk=pdk,
        python=python_class(schematic, pdk, params, requirements=requirements),
        data=data_class(schematic, pdk, params, requirements=requirements),
        package=package,
        cell=from_library(library),
        spice=_file(f"{block}_{pdk_name}_extracted.spice").read_text(),
    )


def _limits(pdk: pdk_lib.Pdk, checked: bool) -> Any:
    """`pdk`'s electromigration limits as the OTA's checks fill them: from
    the estimates that the pool's planning reads, and with `checked` the
    electromigration check's own, the OTA declining none."""
    taken = argparse.Namespace(declined_estimate=[], estimate_override=[])
    return electromigration_main.limits(taken, pdk, checked=checked)


def _conditions(found: _Checked, spec: Spec[Any, Any]) -> list[Condition]:
    """The conditions of the electromigration check's pool."""
    return conditions_of(spec, Tech(_limits(found.pdk, False).pdk), found.target)


def _simulations(prepared_: object) -> list[Simulation]:
    if isinstance(prepared_, Simulation):
        return [prepared_]
    if isinstance(prepared_, Step):
        return list(prepared_.simulations)
    assert isinstance(prepared_, Sequence)
    return list(prepared_)


def _first_stage(found: preparation.Catalog) -> list[tuple[str, bytes, bytes]]:
    """Each invocation of `found` by its id, with each simulation of its
    first stage: its testbench, its package and what its blocks carry, and
    its request, of its testbench, condition, analyses and probes."""
    planned = []
    for entry in found.entries:
        call = entry.call
        method = call.method()
        for simulation in _simulations(
            method.prepare(entry.bench, *call.args, **call.kwargs)
        ):
            request, _ = simulation.shared_request()
            planned.append(
                (entry.id, _bytes(fixture_proto(simulation.bench)), _bytes(request))
            )
    return planned


def _hooks(spec: Spec[Any, Any]) -> tuple[object, ...]:
    """What `spec` declares of its hooks."""
    spec_class_ = type(spec)
    return (
        [
            (state.name, state.typical, state.steered)
            for state in dc_states(spec_class_)
        ],
        [(found.name, found.steered) for found in activities(spec_class_)],
        no_operating_point_reason(spec_class_),
        no_activity_reason(spec_class_),
        no_steering_reason(spec_class_),
        parameters_type(spec_class_),
        requirements_type(spec_class_),
    )


def _testbenches(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> list[tuple[str, bytes]]:
    """Each DC state's and activity's testbench at each of `conditions`."""
    built = []
    for condition in conditions:
        for state in dc_states(type(spec)):
            built.append(
                (state.name, _bytes(fixture_proto(state.testbench(spec, condition))))
            )
        for found in activities(type(spec)):
            period = found.activity(spec, condition)
            built.append((found.name, _bytes(fixture_proto(period.testbench))))
            built.append(
                (found.name, repr((period.transient, period.period_s)).encode())
            )
    return built


def _report(found: _Checked, check: str) -> bytes:
    """The Python check's report of `check`."""
    return _file(found.name(f"{check}_report.binpb")).read_bytes()


def _pool_report(found: _Checked, check: str, spec: Spec[Any, Any]) -> bytes:
    """The report of `check`, one that reads the electromigration check's
    pool, as its action measures it (`pool.main`), with `spec`, of the
    Python check's pool, read with the identity of `spec`'s catalog."""
    conditions = _conditions(found, spec)
    simulations = _Pool.of(found.name("electromigration_simulations")).as_of(
        catalog(spec, conditions).identity
    )
    covered = pool.planned_limits(
        argparse.Namespace(declined_estimate=[], estimate_override=[]), found.pdk
    )
    given = pool.Given(
        target=found.target,
        pdk=covered.pdk,
        package=found.package,
        cell=found.cell,
        spec=spec,
        simulations=simulations,
    )
    if check == "hot_carriers":
        own = _Pool.of(found.name("hot_carriers_simulations")).as_of(
            channels.catalog(spec, conditions).identity
        )
        measure: Callable[[pool.Given], Message] = hot_carriers_main.measuring(own)
    else:
        measure = _POOL_READERS[check].measure
    report = measure(given)
    error = getattr(report, "error", "")
    if error:
        setattr(report, "error", uncovered(error, covered))
    return _bytes(report)


def _electromigration_report(found: _Checked, spec: Spec[Any, Any]) -> bytes:
    """The electromigration check's report, as its action measures it
    (`run_report` of its program), with `spec`."""
    filled = _limits(found.pdk, True)
    pool_ = _Pool.of(found.name("electromigration_simulations"))

    def simulate(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[Any, Any]:
        found_ = catalog(spec, conditions)
        simulations = pool_.as_of(found_.identity)
        found_.validate(simulations.planned, complete=True)
        return prepared(
            spec, found_.bind(("bench", 0), simulations.planned, simulations.results)
        )

    report = measure_target(
        found.cell,
        found.package,
        Tech(filled.pdk),
        spec,
        found.target,
        simulate,
        [],
        filled,
    )
    return _bytes(report)


def _symmetry_catalog(found: _Checked, spec: Spec[Any, Any]) -> preparation.Catalog:
    instance = spec if mirror.needs_operating_point(found.package) else None
    return calibration.catalog(found.pdk, found.package, found.spice, instance)


def _symmetry_report(found: _Checked, spec: Spec[Any, Any]) -> bytes:
    """The symmetry check's report, as its action measures it
    (`measure_symmetry`), with `spec`; the OTA has no group of resistors or
    capacitors, whose units it would read."""
    assert not mirror.needs_units(found.package)
    built = _symmetry_catalog(found, spec)
    simulations = _Pool.of(found.name("symmetry_simulations")).as_of(built.identity)
    built.validate(simulations.planned, complete=True)
    arguments = built.bind(("bench", 0), simulations.planned, simulations.results)
    operating = units = None
    if arguments:
        bench = arguments[0]
        assert isinstance(bench, calibration._CalibrationBench)
        calibrated = calibration.collected(
            bench.calibrated(), found.pdk, found.package, found.spice
        )
        operating, units = calibrated.operating, calibrated.units
    report = symmetry_report(
        found.pdk,
        found.spice,
        found.package,
        operating,
        spec_class=type(spec),
        units=units,
    )
    return _bytes(report)


def _children_arguments(found: _Checked) -> list[str]:
    path = _file(found.name("children_arguments.args"))
    return [line for line in path.read_text().splitlines() if line]


def _children_problems(found: _Checked, spec: Spec[Any, Any]) -> list[str]:
    """What the children test finds of the block's schematic and `spec`'s
    benches (`children.main`)."""
    arguments = _children_arguments(found)
    others = [
        child_lib.other(argument.removeprefix("--other="))
        for argument in arguments
        if argument.startswith("--other=")
    ]
    roots = [("", spec.dut), *children.benches(spec)]
    return children.misplaced(roots, ota, [], others)


def _hook_benches(spec: Spec[Any, Any]) -> list[tuple[str, bytes]]:
    """The children test's benches of `spec`'s hooks."""
    return [
        (name, _bytes(fixture_proto(bench)))
        for name, bench in children.benches(spec)
        if not name.startswith("bench ")
    ]


def _cases() -> list[tuple[str, str]]:
    return [(block, pdk) for block in _BLOCKS for pdk in _PDKS]


class HooksTest(unittest.TestCase):
    maxDiff = None

    def test_the_spec_of_data_declares_the_python_specs_hooks(self) -> None:
        for block, pdk in _cases():
            with self.subTest(block=block, pdk=pdk):
                found = _checked(block, pdk)
                self.assertEqual(_hooks(found.data), _hooks(found.python))

    def test_each_hook_is_the_python_testbench_where_a_check_reads_it(self) -> None:
        for block, pdk in _cases():
            with self.subTest(block=block, pdk=pdk):
                found = _checked(block, pdk)
                conditions = _conditions(found, found.python)
                # Every corner of each kind at the use's supplies.
                self.assertEqual(len(conditions), 75)
                self.assertEqual(_conditions(found, found.data), conditions)
                at = [*conditions, next(iter(nominal.resolve(found.pdk)))]
                self.assertEqual(
                    _testbenches(found.data, at), _testbenches(found.python, at)
                )

    def test_each_check_plans_the_python_simulations_from_a_hook(self) -> None:
        for block, pdk in _cases():
            with self.subTest(block=block, pdk=pdk):
                found = _checked(block, pdk)
                conditions = _conditions(found, found.python)
                pooled = _first_stage(catalog(found.data, conditions))
                # The follower at each condition; the OTA has no activity.
                self.assertEqual(len(pooled), 75)
                self.assertEqual(
                    pooled, _first_stage(catalog(found.python, conditions))
                )
                self.assertEqual(
                    _first_stage(channels.catalog(found.data, conditions)), []
                )
                self.assertEqual(
                    _first_stage(channels.catalog(found.python, conditions)), []
                )
                calibrated = _first_stage(_symmetry_catalog(found, found.data))
                self.assertTrue(calibrated)
                self.assertEqual(
                    calibrated, _first_stage(_symmetry_catalog(found, found.python))
                )
                # The pools that the Python checks planned, of the same
                # invocations.
                for pool_name, made_catalog in (
                    ("electromigration_simulations", catalog(found.data, conditions)),
                    (
                        "hot_carriers_simulations",
                        channels.catalog(found.data, conditions),
                    ),
                    ("symmetry_simulations", _symmetry_catalog(found, found.data)),
                ):
                    planned = _Pool.of(found.name(pool_name)).as_of(
                        made_catalog.identity
                    )
                    made_catalog.validate(planned.planned, complete=True)

    def test_each_check_reports_as_the_python_check(self) -> None:
        for block, pdk in _cases():
            found = _checked(block, pdk)
            for check in sorted([*_POOL_READERS, "hot_carriers"]):
                with self.subTest(block=block, pdk=pdk, check=check):
                    self.assertEqual(
                        _pool_report(found, check, found.data), _report(found, check)
                    )
            with self.subTest(block=block, pdk=pdk, check="electromigration"):
                self.assertEqual(
                    _electromigration_report(found, found.data),
                    _report(found, "electromigration"),
                )
            with self.subTest(block=block, pdk=pdk, check="symmetry"):
                self.assertEqual(
                    _symmetry_report(found, found.data), _report(found, "symmetry")
                )

    def test_the_children_test_finds_the_same_of_the_hooks(self) -> None:
        for block, pdk in _cases():
            with self.subTest(block=block, pdk=pdk):
                found = _checked(block, pdk)
                self.assertEqual(_hook_benches(found.data), _hook_benches(found.python))
                self.assertEqual(_children_problems(found, found.data), [])
                self.assertEqual(_children_problems(found, found.python), [])

    def test_a_hook_that_differs_is_found(self) -> None:
        # The follower's input at a third of the supply, not half.
        bench = _file("ota.bench").read_text()
        follower = '"VIN": vsource(condition().vdd / 2, ac = q("1 V")),'
        self.assertEqual(bench.count(follower), 2)
        changed = bench.replace(follower, follower.replace("/ 2", "/ 3"), 1)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ota.bench"
            path.write_text(changed)
            found = _checked("ota", "gf180mcuD", path)
            conditions = _conditions(found, found.python)
            self.assertNotEqual(
                _testbenches(found.data, conditions[:1]),
                _testbenches(found.python, conditions[:1]),
            )
            self.assertNotEqual(
                _first_stage(catalog(found.data, conditions)),
                _first_stage(catalog(found.python, conditions)),
            )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
