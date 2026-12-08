# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The double tail's bench's instances as its spec's tests call them
(double_tail.bench, double_tail.spec), on a block under test, each picked
at one condition (`call`), its parameters as the spec calls it or changed
(`data_run.parameters_of`, `with_parameters`), and run alone by its type
(`data_run.measured`): for the test that measures the bench beyond its
spec (double_tail_offsets_test.py) and the coupling's regression
(double_tail_coupling_test.py), so that each measures what the spec
checks (decisions/specs.md, "A block's test or script that measures
beyond its spec runs its bench's instances as its spec's tests call them,
...").

A test calls an instance at the corner and the common mode at which the
spec measures it, and at a temperature and under a gradient of its own:
the bench's one fixture, `clocked`, depends on the condition's supply and
common mode alone, so that a call at another temperature, or under a
gradient, is the spec's call there with its condition changed. And it
calls an instance on the fixture of another, as the decisions' cycles on
the gradient test's fixture, at its common mode (`on_fixture_of`).
"""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import (
    DoubleTailParameters,
    DoubleTailRequirements,
)
from ledare import block as block_lib
from ledare.circuit import extraction_pb2
from ledare.layout import cell_pb2
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import data_run, data_spec_pb2
from ledare.spec.conditions import Condition
from ledare.spec.dut import dut_pb2, program
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view, packed_bound_probes
from ledare.spec.measurements.framework.protocol import condition_proto

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
double_tail = DOUBLE_TAIL.generator

# The comparator's spec of data, by its path in the runfiles, which a test
# reads; a script is given it (`--spec`).
SPEC = own_path("blocks/double_tail/double_tail_verification_data_spec.binpb")

# The compiled process gradients assumed by the blocks' specs (blocks/process.txtpb).
_PROCESS = own_path("blocks/process.binpb")


def _process_data() -> Path:
    files = runfiles.Create()
    located = files.Rlocation(_PROCESS) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{_PROCESS} is not in the runfiles")
    return Path(located)


def under_test(
    params: DoubleTailParameters,
    pdk: pdk_lib.Pdk,
    dut: Block | None = None,
    *,
    extraction: extraction_pb2.Extraction | None = None,
    lvs: lvs_report_pb2.LvsReport | None = None,
    cells: Path | cell_pb2.Library | None = None,
    coupling: bool = False,
    sampled: bool = False,
    stress_estimates: Sequence[str] = (),
    stress_scale: float | None = None,
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut` (or of `extraction` with `lvs`), the
    comparator of `params` on `pdk`: its schematic, a verified extraction with
    its LVS report, or a diagnostic copy without one; at the block's
    requirements, with the places of its fingers in `cells` where given, which
    a gradient needs, the wiring's coupling into its sensitive nets where
    `coupling`, which the coupling test reads, Ledare's estimates of the
    devices' mismatch where `sampled`, by which a Monte Carlo sample deals it,
    and the stress estimate or recorded stress scale where given."""
    return program.block_under_test(
        label="//blocks/double_tail:double_tail",
        parameters=params,
        requirements=DOUBLE_TAIL.requirements(pdk.name, DoubleTailRequirements),
        pdk=pdk,
        schematic=double_tail(params, pdk),
        dut=dut,
        extraction=extraction,
        lvs=lvs,
        cells=cells,
        area=False,
        coupling=coupling,
        cases=False,
        mismatch_estimates=[e.name for e in mismatch_estimates.load(pdk)]
        if sampled
        else (),
        stress_estimates=stress_estimates,
        stress_scale=stress_scale,
        process_data=_process_data(),
    )


def call(
    found: data_spec_pb2.DataSpec,
    block: dut_pb2.BlockUnderTest,
    test: str,
    condition: Condition,
) -> data_run.PlannedCalls:
    """The call of the instance that the spec of data `found`'s test `test`,
    `test_<name>`, measures on `block`, at `condition`: of the test's calls
    at its corner, its supply's scale and its common mode, of Monte Carlo
    sample 0, the first, whose fixture is every one's there, with its
    condition's temperature and gradient `condition`'s; its request alone,
    with its fixture and compile inputs. Raises ValueError where the test
    calls none there, or calls them on several fixtures."""
    swept = {name: value for name, value, _ in condition.values}
    given: list[
        tuple[data_run.PlannedCalls, protocol_pb2.Request, protocol_pb2.CompileCall]
    ] = []
    for planned_type in data_run.calls(found, block, [test]).values():
        compile_by_id = {c.id: c for c in planned_type.compile_inputs.calls}
        for request in planned_type.requests.requests:
            compile_call = compile_by_id[request.id]
            if _at(compile_call.condition, condition, swept):
                given.append((planned_type, request, compile_call))
    fixtures = {request.fixture for _, request, _ in given}
    if len(fixtures) != 1:
        raise ValueError(
            f"{test} calls instances on {len(fixtures)} fixtures at {condition.corner}, "
            f"the supply's scale {condition.supply_scale:g} and {swept}, not one"
        )
    planned_type, request, compile_call = given[0]
    picked = protocol_pb2.Request()
    picked.CopyFrom(request)
    picked_compile = protocol_pb2.CompileCall()
    picked_compile.CopyFrom(compile_call)
    at = picked_compile.condition
    at.temperature.CopyFrom(Quantity(value=condition.temperature_c, unit="degC"))
    at.ClearField("gradient")
    if condition.gradient is not None:
        at.gradient.CopyFrom(condition_proto(condition).gradient)
    return data_run.PlannedCalls(
        requests=protocol_pb2.Requests(
            requests=[picked],
            views={picked.fixture: planned_type.requests.views[picked.fixture]}
            if picked.fixture in planned_type.requests.views
            else {},
        ),
        compile_inputs=protocol_pb2.CompileInputs(
            fixtures={
                picked.fixture: planned_type.compile_inputs.fixtures[picked.fixture]
            },
            calls=[picked_compile],
            estimates=planned_type.compile_inputs.estimates,
        ),
    )


def _at(
    message: compile_pb2.Condition,
    condition: Condition,
    swept: dict[str, float],
) -> bool:
    """Whether `message` is at `condition`'s corner, its passives' and its
    supply's scale, of no Monte Carlo sample, and at its own dimensions
    `swept`, each in 1."""
    return (
        message.corner == condition.corner
        and message.passive_corner == condition.passive_corner
        and value_in(message.supply_scale, "1") == condition.supply_scale
        and message.sample == 0
        and {found.name: value_in(found.quantity, "1") for found in message.swept}
        == swept
    )


def on_fixture_of(
    planned_calls: data_run.PlannedCalls, of: data_run.PlannedCalls
) -> data_run.PlannedCalls:
    """`planned_calls`, one call (`call`), its instance's parameters, on the
    fixture and at the condition of `of`, another call of the bench, with
    its bound probes resolved freshly against `of`'s fixture."""
    (request,) = planned_calls.requests.requests
    (other,) = of.requests.requests
    (other_compile,) = of.compile_inputs.calls
    moved = protocol_pb2.Request()
    moved.CopyFrom(request)
    moved.fixture = other.fixture
    moved_compile = protocol_pb2.CompileCall(
        id=moved.id,
        fixture=other.fixture,
        condition=other_compile.condition,
    )
    view = fixture_view(
        of.compile_inputs.fixtures[other.fixture],
        probes=packed_bound_probes(moved.parameters),
    )
    return data_run.PlannedCalls(
        requests=protocol_pb2.Requests(
            requests=[moved],
            views={other.fixture: view},
        ),
        compile_inputs=protocol_pb2.CompileInputs(
            fixtures={other.fixture: of.compile_inputs.fixtures[other.fixture]},
            calls=[moved_compile],
            estimates=of.compile_inputs.estimates,
        ),
    )
