"""The hot carrier check's command line, the main module of a block's
`:<block>_<pdk>_hot_carriers_report` action and the planner of its pool of
channels, `:<block>_<pdk>_hot_carriers_simulations` (ic/ledare/ledare.bzl):

    hot_carriers report --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        [--channel-manifest=<path> --channel-results=<path> ...]
        --report=<path>
    hot_carriers plan --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --requirements-file=<path>] --parameters-file=<path>
        --simulation-plan-out=<path> --simulation-requests-out=<path> ...

`report` reads the circuit that the block's layout action drew, the PDK's
answer to the hazard, `hot_carriers`, from its sign-off file
(`signoff.load`), filled from Ledare's estimates of its figures that the
PDK leaves out, each from its library (`check_estimates.load`), each
terminal's current and voltage at the block's DC states from the
electromigration check's pool, `:<block>_<pdk>_electromigration_simulations`,
and each MOSFET's channel current over its activities' periods from the
check's own (`--channel-...`; signoff/channels.py), planning neither
(given no
pool, as tests, scratch code and a sweep run it, it simulates them
itself), and writes its HotCarriersReport, binary, whether or not the
block passes, without what the target lists, as every program of a check
that only reads the pool does (signoff/pool.py's `main`): the report of
`measure`,
the check's function of what it measures from, which a sweep calls too.
Its test, `:<block>_<pdk>_hot_carriers`, is ic/ledare/signoff/reading.py's
`hot_carriers`, with hot_carriers_reading.py's verdict, which this program
doesn't contain. `plan` plans the pool of channels, as the electromigration
check's program plans its own, at the same conditions.
"""

from __future__ import annotations

import argparse
import importlib
import os
import sys
import tempfile
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import check_estimates, estimates_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.hot_carriers_estimates_listing import ESTIMATES
from ic.ledare.schematic.schematic import Generator
from ic.ledare.signoff import channels, pool
from ic.ledare.signoff.channels import Channels
from ic.ledare.signoff.electromigration.at import At
from ic.ledare.signoff.electromigration.entering import Waveforms
from ic.ledare.signoff.electromigration.simulation import catalog as dc_catalog
from ic.ledare.signoff.electromigration.simulation import (
    conditions_of,
    prepared,
    voltages,
)
from ic.ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ic.ledare.signoff.hot_carriers.hot_carriers import Readings, measure_target
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec

# What the check reads of its pool of channels at its conditions.
ReadChannels = Callable[[Spec[Any, Any], Sequence[Condition]], dict[At, Channels]]


def estimated(pdk: pdk_lib.Pdk) -> list[estimates_pb2.PdkEstimate]:
    """Ledare's estimates of the hazard's figures on `pdk`, each from its
    library."""
    return check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)


# Each DC state's currents into each terminal, and its terminals' voltages.
_States = tuple[dict[At, Any], dict[At, Any]]


def _states(spec: Spec[Any, Any], benches: Sequence[object]) -> _States:
    """Each DC state's currents and voltages at each condition, from the
    electromigration check's benches, bound to its results."""
    currents = {
        at: found
        for at, found in prepared(spec, benches).items()
        if not isinstance(found, Waveforms)
    }
    return currents, dict(voltages(spec, benches).states)


def _simulated_states(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> _States:
    """Each DC state's currents and voltages at each of `conditions`,
    simulated in process, once for both."""
    found = dc_catalog(spec, conditions)
    if not found.entries:
        return {}, {}
    with tempfile.TemporaryDirectory(prefix="ledare-hot-carriers-") as directory:
        planned, results = preparation.local(found, Path(directory))
        return _states(spec, found.bind(("bench", 0), planned, results))


def channel_reader(simulations: pool.Simulations | None) -> ReadChannels:
    """What the check reads of its pool of channels, `simulations`, bound
    to its results, or, given none, simulated in process
    (signoff/channels.py's `bound` and `simulated`)."""

    def read(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> dict[At, Channels]:
        if simulations is None:
            return channels.simulated(spec, conditions)
        return channels.bound(
            simulations.planned, simulations.results, spec, conditions
        )

    return read


def measuring(
    own: pool.Simulations | None,
) -> Callable[[pool.Given], hot_carriers_report_pb2.HotCarriersReport]:
    """The check's function of what it measures from, given its pool of
    channels, `own`: the report of the block's MOSFETs at their least
    lengths, against the PDK's answer filled from Ledare's estimates
    (`check_estimates.filled`)."""

    def measure(given: pool.Given) -> hot_carriers_report_pb2.HotCarriersReport:
        filled = check_estimates.filled(
            signoff_lib.load(given.pdk), estimated(given.pdk)
        )
        states = pool.reader(given.simulations, _states, _simulated_states)
        of_channels = channel_reader(own)

        def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
            currents, volts = states(spec, conditions)
            return Readings(currents, volts, of_channels(spec, conditions))

        return measure_target(
            given.package, given.pdk, filled, given.spec, given.target, read
        )

    return measure


# The check's function of what it measures from, which a sweep calls too,
# simulating the channels in process.
measure = measuring(None)


def _channel_pool(argv: Sequence[str]) -> tuple[list[str], pool.Simulations | None]:
    """`argv` without the arguments that name the pool of channels, and
    that pool, None where they name none."""
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--channel-manifest")
    parser.add_argument("--channel-results", action="append", default=[])
    found, rest = parser.parse_known_args(argv)
    if not found.channel_manifest:
        return rest, None
    planned = preparation_pb2.Preparation.FromString(
        Path(found.channel_manifest).read_bytes()
    )
    results = preparation.Results(
        [Path(path) for path in found.channel_results], [], planned.combined
    )
    return rest, pool.Simulations(planned, results)


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _spec(
    args: argparse.Namespace, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
) -> Spec[Any, Any] | None:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements, as the electromigration check's planner
    builds it; None for a block without one."""
    if not args.spec:
        return None
    generator = _import(args.generator)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    spec_class = _import(args.spec)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    params = parameters.parse(
        Path(args.parameters_file).read_text(),
        generator.parameters_type,
        args.parameters_file,
    )
    schematic = generator(params, pdk)
    if schematic.package != package:
        raise ValueError(
            f"{args.generator} doesn't build the circuit that was laid out, "
            f"{package.top}, from {args.parameters_file}"
        )
    requirements = requirements_lib.read(
        spec_class,
        Path(args.requirements_file) if args.requirements_file else None,
        f"{args.spec} on {pdk.name}",
    )
    return spec_class(schematic, pdk, params, requirements=requirements)


def plan(argv: Sequence[str]) -> int:
    """Plans the pool of channels: each activity's transient at each
    condition of the electromigration check's pool, or none where the
    check simulates nothing (a block without an activity) or fails before
    simulating (a use without a lifetime, or that the limits don't cover),
    which the report says."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("the hot carrier check's planning must use one CPU")
    parser = argparse.ArgumentParser(description="Plans the channels' pool.")
    parser.add_argument("--input-paths", action="store_true")
    for flag in ("--pdk", "--block", "--generator", "--circuit", "--parameters-file"):
        parser.add_argument(flag, required=True)
    for flag in ("--spec", "--requirements-file", "--simulation-previous"):
        parser.add_argument(flag)
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    parser.add_argument("--simulation-plan-out", required=True)
    parser.add_argument("--simulation-requests-out", required=True)
    parser.add_argument("--simulation-stages", type=int, default=1)
    parser.add_argument("--simulation-final", action="store_true")
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    args = arguments.parse(parser, argv)
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = _spec(args, pdk, package)
    conditions: list[Condition] = []
    if spec is not None:
        try:
            conditions = conditions_of(
                spec, Tech(pool.planned_limits(args, pdk).pdk), args.block
            )
        except ValueError:
            # The report says it, as the electromigration check's does.
            conditions = []
    found = channels.catalog(spec, conditions)
    previous = (
        preparation_pb2.Preparation.FromString(
            Path(args.simulation_previous).read_bytes()
        )
        if args.simulation_previous
        else None
    )
    planned = preparation.plan_stage(
        found,
        previous,
        preparation.Results(
            [Path(path) for path in args.simulation_results],
            [Path(path) for path in args.simulation_mismatch_results],
            previous.combined if previous is not None else (),
        ),
        Path(args.simulation_requests_out),
        args.simulation_stages,
    )
    if args.simulation_final and (
        any(not item.complete for item in planned.invocations)
        or any(Path(args.simulation_requests_out).iterdir())
    ):
        raise ValueError("the activities' channels exceeded their allocated stages")
    Path(args.simulation_plan_out).write_bytes(
        planned.SerializeToString(deterministic=True)
    )
    return 0


def main(argv: Sequence[str]) -> int:
    if argv and argv[0] == "plan":
        return plan(argv[1:])
    rest, own = _channel_pool(argv)
    return pool.main(
        rest,
        "Checks a block's MOSFETs at their least lengths for hot carriers.",
        measuring(own),
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
