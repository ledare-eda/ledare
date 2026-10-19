"""Checks a block against its spec: the main module of `ledare_block` tests.

Builds the block from its generator, parameters and PDK, then runs each test
of the spec at each of its conditions. Each method and condition is a
unittest test case so Bazel can schedule them in separate shards. A case
fails if an expectation fails or the test raises. The shard's report is
written as a SpecReport textproto to Bazel's undeclared outputs.

Usage (see ic/ledare/ledare.bzl):

    runner --generator=module:function --spec=module:Class --params=<rlocation>
           --pdk=sky130A --block=//ic/blocks/inverter:inverter
           [--layout=module:function]
           [--extracted=<rlocation> --lvs=<rlocation>]
           [--test=method ... | --skip-test=method ...]
           [--inline-measurements]

With --layout, the block's layout generator, the spec's tests can measure
the block's layout (`Spec.layout_size`), which it draws when a test asks.
With --extracted, the block under test is the netlist extracted from its
layout instead of its schematic (see ic/ledare/layout/extracted.py), and
--lvs is the binary LvsReport of the layout: if the layout doesn't pass LVS,
or the report is of another layout, the test fails without simulating.
"""

from __future__ import annotations

import argparse
import importlib
import math
import os
import sys
import threading
import traceback
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import parameters
from ic.ledare.circuit import canonical
from ic.ledare.layout import extracted, places, verification_pb2
from ic.ledare.layout.fingers import FingerError
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.parallel import map_conditions
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator
from ic.ledare.spec import measurement_pb2, spec_report_pb2
from ic.ledare.spec import measurements as measurement_lib
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from tools.python.sharded_unittest import shard_tests


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:attribute, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)


_Outcome = tuple[list[spec_report_pb2.Measurement], spec_report_pb2.TestError | None]


class SpecRun:
    """Runs a spec's tests and collects the report."""

    def __init__(
        self,
        spec: spec_lib.Spec,
        report: spec_report_pb2.SpecReport,
        measured: Mapping[str, Mapping[int, spec_lib.MeasuredValues]] | None = None,
    ) -> None:
        self.spec = spec
        self.report = report
        self.measured = measured

    @staticmethod
    def test_names(spec_class: type[spec_lib.Spec]) -> list[str]:
        """The names of a spec's test methods, sorted."""
        return [
            name
            for name in sorted(dir(spec_class))
            if spec_lib.conditions_of(getattr(spec_class, name)) is not None
        ]

    def tests(self) -> list[str]:
        return self.test_names(type(self.spec))

    def run_test(
        self, name: str, conditions: Sequence[Condition] | None = None
    ) -> list[str]:
        """Runs test `name` at the given conditions, or all its declared ones.
        Returns failure messages."""
        method = getattr(self.spec, name)
        declared = spec_lib.conditions_of(getattr(type(self.spec), name))
        assert declared is not None
        if conditions is None:
            conditions = list(declared.resolve(self.spec.pdk))

        def evaluate(
            condition: Condition,
        ) -> tuple[list[spec_report_pb2.Measurement], spec_report_pb2.TestError | None]:
            recording = spec_lib.record(name, condition)
            try:
                plan = spec_lib.measurements_of(method)
                if plan is None:
                    method(condition)
                else:
                    if self.measured is None:
                        values = spec_lib.MeasuredValues(
                            tuple(
                                spec_lib.evaluate(
                                    lambda sample: measurement_lib.measure(
                                        self.spec, plan, sample
                                    ),
                                    plan.conditions(condition),
                                )
                            )
                        )
                    else:
                        index = list(declared.resolve(self.spec.pdk)).index(condition)
                        values = self.measured[name][index]
                    method(condition, values)
            except Exception:  # noqa: BLE001 - reported as a test error.
                return recording.measurements, spec_report_pb2.TestError(
                    test=name,
                    condition=condition.proto(),
                    message=traceback.format_exc(),
                )
            return recording.measurements, None

        outcomes: list[_Outcome] = map_conditions(evaluate, conditions)

        failures: list[str] = []
        for condition, (measurements, error) in zip(conditions, outcomes):
            self.report.measurements.extend(measurements)
            if error is not None:
                self.report.errors.append(error)
                failures.append(f"[{condition.describe()}] raised:\n{error.message}")
            for measurement in measurements:
                if not measurement.passed:
                    failures.append(
                        f"[{condition.describe()}] {measurement.label} = "
                        f"{measurement.value:.6g} {measurement.unit}, "
                        f"limit {describe_limit(measurement.limit)}"
                    )
            if not measurements and error is None:
                failures.append(f"[{condition.describe()}] made no expectations")
        return failures

    def condition_cases(
        self, tests: Sequence[str] = (), skip: Sequence[str] = ()
    ) -> unittest.TestSuite:
        """Cases for the selected methods, to partition over Bazel shards.

        BUILD scheduling overrides select individual methods; the default
        group excludes them. Reject unknown names so a stale declaration
        cannot silently skip a method or create an empty override target.
        """
        names = self.tests()
        unknown = sorted((set(tests) | set(skip)) - set(names))
        if unknown:
            raise ValueError(
                f"{type(self.spec).__name__} has no test {', '.join(unknown)}"
            )
        suite = unittest.TestSuite()
        for name in names:
            if (tests and name not in tests) or name in skip:
                continue
            declared = spec_lib.conditions_of(getattr(type(self.spec), name))
            assert declared is not None
            for index, condition in enumerate(declared.resolve(self.spec.pdk)):

                def check(
                    case: unittest.TestCase,
                    name: str = name,
                    condition: Condition = condition,
                ) -> None:
                    failures = self.run_test(name, [condition])
                    if failures:
                        case.fail(
                            f"{len(failures)} failure(s):\n" + "\n".join(failures)
                        )

                case_class = type(name, (unittest.TestCase,), {"runTest": check})
                case_class.__qualname__ = (
                    f"{type(self.spec).__name__}.{name}"
                    f"[{index:04d}: {condition.describe()}]"
                )
                suite.addTest(case_class())
        return suite


def describe_limit(limit: spec_report_pb2.Limit) -> str:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return f">= {limit.at_least:.6g}"
    if kind == "at_most":
        return f"<= {limit.at_most:.6g}"
    return f"in [{limit.between.low:.6g}, {limit.between.high:.6g}]"


def summarize(report: spec_report_pb2.SpecReport) -> None:
    """Fills in `report.expectations` from its measurements."""
    groups: dict[tuple[str, str], list[spec_report_pb2.Measurement]] = {}
    for measurement in report.measurements:
        groups.setdefault((measurement.test, measurement.label), []).append(measurement)
    del report.expectations[:]
    for (test, label), measurements in sorted(groups.items()):
        # NaN (e.g. a failed measurement) counts as the worst.
        worst = min(
            measurements,
            key=lambda m: (
                -math.inf if math.isnan(m.relative_margin) else m.relative_margin
            ),
        )
        failures = sum(1 for m in measurements if not m.passed)
        report.expectations.add(
            test=test,
            label=label,
            passed=failures == 0,
            evaluations=len(measurements),
            failures=failures,
            worst=worst,
        )


_M_PER_NM = 1e-9

P = TypeVar("P", bound=Message)


def layout_size(
    layout: LayoutGenerator[P] | None, params: P, pdk: pdk_lib.Pdk
) -> Callable[[], spec_lib.LayoutSize] | None:
    """How a spec measures the layout that `layout` draws from `params`, or
    None without a layout generator. It draws the layout when a test first
    asks, once, also for tests at many conditions at once, so that specs
    that don't measure it don't draw it."""
    if layout is None:
        return None
    generator = layout
    lock = threading.Lock()
    drawn: list[spec_lib.LayoutSize] = []

    def size() -> spec_lib.LayoutSize:
        with lock:
            if not drawn:
                box = generator(params, pdk).bbox
                drawn.append(
                    spec_lib.LayoutSize(
                        width=box.width * _M_PER_NM, height=box.height * _M_PER_NM
                    )
                )
            return drawn[0]

    return size


def with_places(
    dut: Block, layout: LayoutGenerator[P] | None, params: P, pdk: pdk_lib.Pdk
) -> Block:
    """`dut`, with the places of its fingers if the block has a layout
    generator, `layout`: from the cell that it draws from `params`, and if
    `dut` is the extracted netlist, from the points of its devices there
    too (see ic/ledare/layout/places.py). They are found when a test first
    simulates under a gradient."""
    return dut if layout is None else places.attach(dut, layout, params, pdk)


def run_spec(
    spec_class: type[spec_lib.Spec],
    dut: Block,
    pdk: pdk_lib.Pdk,
    params: P,
    report: spec_report_pb2.SpecReport,
    tests: Sequence[str] = (),
    layout: LayoutGenerator[P] | None = None,
) -> spec_report_pb2.SpecReport:
    """Runs the spec's tests (all, or those named in `tests`) on `dut` at all
    their conditions, recording into `report`, which it returns summarized.
    Failures are in the report rather than raised. `layout` is the block's
    layout generator, if it has one, for tests that measure its layout or
    simulate it under a gradient (see `with_places`)."""
    run = SpecRun(
        spec_class(
            with_places(dut, layout, params, pdk),
            pdk,
            params,
            layout_size(layout, params, pdk),
        ),
        report,
    )
    names = run.tests()
    unknown = sorted(set(tests) - set(names))
    if unknown:
        raise ValueError(
            f"{spec_class.__name__} has no test {', '.join(unknown)}; "
            f"it has {', '.join(names)}"
        )
    for name in names:
        if not tests or name in tests:
            run.run_test(name)
    summarize(report)
    return report


def _print_summary(report: spec_report_pb2.SpecReport) -> None:
    print(f"\nSpec report for {report.block} on {report.pdk} ({report.module}):")
    for summary in report.expectations:
        worst = summary.worst
        status = "PASS" if summary.passed else "FAIL"
        print(
            f"  {status} {summary.test}/{summary.label}: worst "
            f"{worst.value:.6g} {worst.unit} ({describe_limit(worst.limit)}, "
            f"margin {worst.relative_margin:+.1%}) over {summary.evaluations} "
            f"conditions"
        )
    for error in report.errors:
        print(f"  ERROR {error.test}: {error.message.splitlines()[-1]}")


def _write_report(report: spec_report_pb2.SpecReport) -> None:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    if not directory:
        return
    shard = os.environ.get("TEST_SHARD_INDEX")
    name = f"spec_report_{shard}.textproto" if shard else "spec_report.textproto"
    Path(directory, name).write_text(text_format.MessageToString(report))


def _support_sharding() -> None:
    """Tells Bazel that the test shards (or fails in every shard)."""
    status_file = os.environ.get("TEST_SHARD_STATUS_FILE")
    if status_file:
        Path(status_file).touch()


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _load_params(
    generator: Generator[Message], path: str, direct: bool = False
) -> Message:
    text = (Path(path) if direct else _runfile(path)).read_text()
    return parameters.parse(text, generator.params_type, path)


def layout_generator(
    reference: str, generator: Generator[Message]
) -> LayoutGenerator[Message]:
    """The layout generator that `reference` ("module:attribute") names,
    after checking that it lays out the block's schematic, `generator`, so
    that a spec measures the layout of the block that it checks."""
    imported = _import(reference)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{reference} is not a layout generator")
    if imported.schematic is not generator:
        raise TypeError(
            f"{reference} lays out {imported.schematic.name}, not the block's "
            f"schematic, {generator.name}"
        )
    layout: LayoutGenerator[Message] = imported
    return layout


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--params", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--block", required=True)
    parser.add_argument("--layout")
    parser.add_argument("--extracted")
    parser.add_argument("--lvs")
    parser.add_argument("--input-paths", action="store_true")
    parser.add_argument("--measurement-batch-index", type=int)
    parser.add_argument("--measurement-batch-count", type=int)
    parser.add_argument("--measurement-output")
    parser.add_argument("--measurement-input", action="append", default=[])
    parser.add_argument("--inline-measurements", action="store_true")
    selected = parser.add_mutually_exclusive_group()
    selected.add_argument("--test", action="append", default=[])
    selected.add_argument("--skip-test", action="append", default=[])
    args = parser.parse_args(argv)
    if bool(args.extracted) != bool(args.lvs):
        parser.error("--extracted and --lvs go together")
    batch_options = (
        args.measurement_batch_index,
        args.measurement_batch_count,
        args.measurement_output,
    )
    batching = any(option is not None for option in batch_options)
    if batching and not all(option is not None for option in batch_options):
        parser.error("measurement batch index, count and output go together")
    if batching or args.measurement_input or args.inline_measurements:
        if len(args.test) != 1 or args.skip_test:
            parser.error("measurement scheduling requires exactly one --test")
    if batching and args.measurement_input:
        parser.error("a measurement action cannot consume measurement batches")
    if args.inline_measurements and (batching or args.measurement_input):
        parser.error(
            "--inline-measurements cannot be combined with measurement batches"
        )

    imported = _import(args.generator)
    if not isinstance(imported, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    generator: Generator[Message] = imported
    spec_class = _import(args.spec)
    if not (isinstance(spec_class, type) and issubclass(spec_class, spec_lib.Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    if not (batching or args.measurement_input or args.inline_measurements):
        missing = []
        for name in SpecRun.test_names(spec_class):
            if (args.test and name not in args.test) or name in args.skip_test:
                continue
            plan = spec_lib.measurements_of(getattr(spec_class, name))
            if plan is not None:
                schedule = (
                    "gradient_test()"
                    if isinstance(plan, spec_lib.Gradients)
                    else "spec_test(batches=1)"
                )
                missing.append(f'    "{name}": {schedule},')
        if missing:
            package = args.block.removeprefix("//").split(":")[0]
            build_file = f"{package}/BUILD.bazel" if package else "BUILD.bazel"
            parser.error(
                f"{args.spec} has declared measurements without explicit Bazel "
                f"scheduling. Add entries to ledare_block(test_schedule=...) "
                f"in {build_file}:\n" + "\n".join(missing) + "\n"
                "Choose batches to distribute measurements over Bazel actions "
                "(batches=1 is valid), or spec_test(workers=1) to explicitly "
                "run them in process. Larger workers values reserve the "
                "corresponding CPUs per shard."
            )
    layout = layout_generator(args.layout, generator) if args.layout else None

    pdk = pdk_lib.load(args.pdk)
    params = _load_params(generator, args.params, direct=args.input_paths)
    schematic = generator(params, pdk)
    lvs = None
    if args.extracted:
        lvs_file = Path(args.lvs) if args.input_paths else _runfile(args.lvs)
        extracted_file = (
            Path(args.extracted) if args.input_paths else _runfile(args.extracted)
        )
        lvs = verification_pb2.LvsReport.FromString(lvs_file.read_bytes())
        try:
            dut = extracted.block(schematic, extracted_file.read_text(), lvs)
        except extracted.UnverifiedError as error:
            message = (
                f"Not simulated: {error}. See {args.block}_{pdk.name}_lvs for "
                "netgen's report."
            )
            print(message)
            # The report says why there are no results, and datasheets show
            # its column as unverified.
            _write_report(
                spec_report_pb2.SpecReport(
                    block=args.block,
                    pdk=pdk.name,
                    module=schematic.name,
                    netlist=spec_report_pb2.SpecReport.EXTRACTED,
                    lvs=lvs,
                    errors=[spec_report_pb2.TestError(test="lvs", message=message)],
                )
            )
            _support_sharding()
            return 1
        netlist = spec_report_pb2.SpecReport.EXTRACTED
    else:
        dut = schematic
        netlist = spec_report_pb2.SpecReport.SCHEMATIC
    report = spec_report_pb2.SpecReport(
        block=args.block, pdk=pdk.name, module=dut.name, netlist=netlist, lvs=lvs
    )
    declared = spec_lib.params_type(spec_class)
    if declared is not None and not isinstance(params, declared):
        raise TypeError(
            f"{args.spec} checks {declared.__name__} parameters, but the generator "
            f"takes {type(params).__name__}"
        )
    dut = with_places(dut, layout, params, pdk)
    instance = spec_class(dut, pdk, params, layout_size(layout, params, pdk))
    measured = None
    if batching or args.measurement_input:
        measurement_run = measurement_lib.MeasurementRun(instance, report, args.test[0])
        if batching:
            if os.environ.get("LEDARE_WORKERS", "1") != "1":
                raise ValueError("measurement actions must use one CPU")
            batch = measurement_run.batch(
                args.measurement_batch_index, args.measurement_batch_count
            )
            Path(args.measurement_output).write_bytes(
                batch.SerializeToString(deterministic=True)
            )
            return 0
        batches = [
            measurement_pb2.MeasurementBatch.FromString(_runfile(path).read_bytes())
            for path in args.measurement_input
        ]
        measured = {args.test[0]: measurement_run.collect(batches)}
    run = SpecRun(instance, report, measured)

    suite = unittest.TestSuite()

    def check_determinism(case: unittest.TestCase) -> None:
        hashes = {
            canonical.content_hash(generator.build_uncached(params, pdk).package)
            for _ in range(2)
        }
        hashes.add(canonical.content_hash(schematic.package))
        if len(hashes) != 1:
            case.fail(
                f"{args.generator} is not deterministic: building the block "
                "several times gave different circuits"
            )

    determinism = type(
        "Determinism", (unittest.TestCase,), {"runTest": check_determinism}
    )
    suite.addTest(determinism())

    def check_places(case: unittest.TestCase) -> None:
        assert dut.places is not None
        try:
            dut.places()
        except (places.PlacesError, FingerError) as error:
            case.fail(f"a gradient can't place the fingers of {dut.name}: {error}")

    if args.extracted and dut.places is not None:
        # Every extracted device is a drawn finger, with its nets, so that
        # a gradient shifts each where it is, whether or not a test uses
        # one.
        suite.addTest(type("Places", (unittest.TestCase,), {"runTest": check_places})())
    suite.addTests(run.condition_cases(args.test, args.skip_test))
    if not run.tests():
        print(f"{args.spec} has no tests (methods decorated with @spec)")
        return 1

    _support_sharding()
    suite = shard_tests(
        suite,
        shard_count=int(os.environ.get("TEST_TOTAL_SHARDS", "1")),
        shard_index=int(os.environ.get("TEST_SHARD_INDEX", "0")),
    )
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    summarize(report)
    _print_summary(report)
    _write_report(report)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
