"""The StrongARM's bench's instances as its spec's tests call them
(strongarm.bench, strongarm.spec), on a block under test, each picked at
one condition and run alone by its type (ledare/spec/data_run.py, `calls`
and `answered_alone`), its parameters as the spec calls it or changed: for
the tests that measure the bench beyond its spec
(strongarm_offsets_test.py, strongarm_history_test.py,
strongarm_bench_test.py) and the characterization of a sweep's variants
(characterize.py), so that each measures the fixture that the spec checks
(decisions/specs.md, "A block's test or script that measures beyond its
spec runs its bench's instances as its spec's tests call them, ...").

A test calls an instance at the corner and the common mode at which the
spec measures it, and at a temperature and under a gradient of its own:
the bench's one fixture, `clocked`, depends on the condition's supply and
common mode alone, so that a call at another temperature, or under a
gradient, is the spec's call there with its condition changed.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import TypeVar, cast

from google.protobuf.message import Message

from blocks.strongarm import strongarm_parameters
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare.layout.cell import Cell
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import data_run, data_spec_pb2
from ledare.spec.conditions import Condition
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.protocol import condition_proto, pack, unpack

M = TypeVar("M", bound=Message)

# The comparator's spec of data, by its path in the runfiles, which a test
# reads; a script is given it (`--spec`).
SPEC = "_main/blocks/strongarm/strongarm_data_spec.binpb"


def under_test(
    params: StrongArmParameters,
    pdk: pdk_lib.Pdk,
    dut: Block,
    *,
    lvs: lvs_report_pb2.LvsReport | None = None,
    places: Callable[[], Cell] | None = None,
    sampled: bool = False,
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut`, the comparator of `params` on `pdk`:
    its schematic, or a block extracted from its layout, whose LVS report is
    `lvs`, or a copy of either that a diagnostic changes, without one; at
    the block's requirements, with the places of its fingers in the cell
    `places` where given, which a gradient needs, Ledare's estimates of the
    devices' mismatch where `sampled`, by which a Monte Carlo sample deals
    it, and none of a finger's stress, which an extracted `dut` carries as
    the check that it repeats chose it (`runner.with_recorded_stress`)."""
    return dut_lib.block_under_test(
        label="//blocks/strongarm:strongarm",
        reference="blocks.strongarm.strongarm:strongarm",
        generator=cast(Generator[Message], strongarm),
        parameters=params,
        requirements=strongarm_parameters.requirements(pdk.name),
        pdk=pdk,
        schematic=strongarm(params, pdk),
        dut=dut,
        lvs=lvs,
        places=places,
        area=None,
        coupling=False,
        estimated=mismatch_estimates.load(pdk) if sampled else (),
        stressed=(),
        declined=(),
        overrides={},
        # The gradients that the spec assumes (blocks/process.py).
        process="blocks.process",
        cases=False,
    )


def call(
    found: data_spec_pb2.DataSpec,
    block: dut_pb2.BlockUnderTest,
    test: str,
    condition: Condition,
) -> protocol_pb2.Requests:
    """The call of the instance that the spec of data `found`'s test `test`,
    `test_<name>`, measures on `block`, at `condition`: of the test's calls
    at its corner, its supply's scale and its common mode, of Monte Carlo
    sample 0, the first, whose fixture is every one's there, with its
    condition's temperature and gradient `condition`'s; its request alone,
    with its fixture. Raises ValueError where the test calls none there, or
    calls them on several fixtures."""
    swept = {name: value for name, value, _ in condition.values}
    given = [
        (requests, request)
        for requests in data_run.calls(found, block, [test]).values()
        for request in requests.requests
        if _at(request.plan.condition, condition, swept)
    ]
    fixtures = {request.fixture for _, request in given}
    if len(fixtures) != 1:
        raise ValueError(
            f"{test} calls instances on {len(fixtures)} fixtures at {condition.corner}, "
            f"the supply's scale {condition.supply_scale:g} and {swept}, not one"
        )
    requests, request = given[0]
    picked = protocol_pb2.Request()
    picked.CopyFrom(request)
    at = picked.plan.condition
    at.temperature.CopyFrom(Quantity(value=condition.temperature_c, unit="degC"))
    at.ClearField("gradient")
    if condition.gradient is not None:
        at.gradient.CopyFrom(condition_proto(condition).gradient)
    return protocol_pb2.Requests(
        pdk=requests.pdk,
        requests=[picked],
        fixtures={picked.fixture: requests.fixtures[picked.fixture]},
    )


def _at(
    message: protocol_pb2.Condition,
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


def parameters_of(requests: protocol_pb2.Requests, kind: type[M]) -> M:
    """The parameters, of type `kind`, of `requests`, one call (`call`)."""
    (request,) = requests.requests
    return unpack(request.parameters, kind)


def with_parameters(
    requests: protocol_pb2.Requests, parameters: Message
) -> protocol_pb2.Requests:
    """`requests`, one call (`call`), with its parameters `parameters`."""
    changed = protocol_pb2.Requests()
    changed.CopyFrom(requests)
    (request,) = changed.requests
    request.parameters.CopyFrom(pack(parameters))
    return changed


def measured(
    made: data_run.Made,
    requests: protocol_pb2.Requests,
    pdk: pdk_lib.Pdk,
    kind: type[M],
    *,
    timeout: int = 3600,
) -> M:
    """The result, of type `kind`, of `requests`, one call (`call`) of the
    type whose class is `made`, on `pdk`, run alone, a search through its
    advances, each session at most `timeout` seconds; raises ValueError
    with the error that its type gives instead."""
    (response,) = data_run.answered_alone(made, requests, pdk, timeout=timeout).values()
    if response.WhichOneof("outcome") != "result":
        raise ValueError(f"{response.id}: {response.error}")
    return unpack(response.result, kind)
