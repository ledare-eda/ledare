"""The current DAC's bench's instances as its spec's tests call them
(current_dac.bench, current_dac.spec), on a block under test, each picked at
one condition and run alone by its type (ledare/spec/data_run.py, `calls`
and `answered_alone`), its parameters as the spec calls it or changed: for
the bench's tests, which simulate its fixtures through its types
(current_dac_bench_test.py), and the characterization of a sweep's variants
beyond the spec (characterize.py), so that both measure the fixtures that
the spec checks (decisions/specs.md, "A block's test or script that
measures beyond its spec runs its bench's instances as its spec's tests
call them, ...").
"""

from __future__ import annotations

from collections.abc import Mapping
from typing import TypeVar, cast

from google.protobuf.message import Message

from blocks.current_dac import current_dac_parameters
from blocks.current_dac.current_dac import current_dac
from blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.spec import data_run, data_spec_pb2
from ledare.spec.conditions import nominal
from ledare.spec.dut import dut as dut_lib
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.protocol import pack, unpack

M = TypeVar("M", bound=Message)

# The DAC's spec of data, by its path in the runfiles, which a test reads;
# a script is given it (`--spec`).
SPEC = "_main/blocks/current_dac/current_dac_data_spec.binpb"


def under_test(
    params: CurrentDacParameters,
    pdk: pdk_lib.Pdk,
    dut: Block,
    *,
    lvs: lvs_report_pb2.LvsReport | None = None,
    sampled: bool = False,
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of `dut`, the DAC of `params` on `pdk`: its
    schematic, or a block extracted from its layout, whose LVS report is
    `lvs`, or a copy of either that a diagnostic changes, without one; at
    the block's requirements, with Ledare's estimates of the devices'
    mismatch where `sampled`, by which a Monte Carlo sample deals it, and
    none of a finger's stress, which an extracted `dut` carries as the
    check that it repeats chose it (`runner.with_recorded_stress`)."""
    return dut_lib.block_under_test(
        label="//blocks/current_dac:current_dac",
        reference="blocks.current_dac.current_dac:current_dac",
        generator=cast(Generator[Message], current_dac),
        parameters=params,
        requirements=current_dac_parameters.requirements(pdk.name),
        pdk=pdk,
        schematic=current_dac(params, pdk),
        dut=dut,
        lvs=lvs,
        places=None,
        area=None,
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
    pdk: pdk_lib.Pdk,
    *,
    supply_scale: float = 1.0,
    sample: int = 0,
    swept: Mapping[str, float] | None = None,
) -> protocol_pb2.Requests:
    """The call of the instance that the spec of data `found`'s test `test`,
    `test_<name>`, measures on `block`, at `pdk`'s nominal corner and
    temperature, `supply_scale` and the test's own dimensions `swept`, each
    in 1, and of its Monte Carlo sample `sample`, 0 for none: its request
    alone, with its fixture. Raises ValueError where the test calls none
    there, or several."""
    (typical,) = nominal.resolve(pdk)
    wanted = dict(swept or {})
    given = [
        (requests, request)
        for requests in data_run.calls(found, block, [test]).values()
        for request in requests.requests
        if _at(
            request.plan.condition,
            typical.corner,
            typical.passive_corner,
            typical.temperature_c,
            supply_scale,
            sample,
            wanted,
        )
    ]
    if len(given) != 1:
        raise ValueError(
            f"{test} calls {len(given)} instances at the nominal corner and "
            f"temperature, the supply's scale {supply_scale:g}, sample {sample} "
            f"and {wanted}, not one"
        )
    ((requests, request),) = given
    return protocol_pb2.Requests(
        pdk=requests.pdk,
        requests=[request],
        fixtures={request.fixture: requests.fixtures[request.fixture]},
    )


def _at(
    condition: protocol_pb2.Condition,
    corner: str,
    passive_corner: str,
    temperature_c: float,
    supply_scale: float,
    sample: int,
    swept: Mapping[str, float],
) -> bool:
    """Whether `condition` is at `corner`, the passives' `passive_corner`,
    `temperature_c`, `supply_scale` and no gradient, of Monte Carlo sample
    `sample`, and at the block's own dimensions `swept`, each in 1."""
    return (
        condition.corner == corner
        and condition.passive_corner == passive_corner
        and not condition.HasField("gradient")
        and value_in(condition.temperature, "degC") == temperature_c
        and value_in(condition.supply_scale, "1") == supply_scale
        and condition.sample == sample
        and {found.name: value_in(found.quantity, "1") for found in condition.swept}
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
) -> M:
    """The result, of type `kind`, of `requests`, one call (`call`) of the
    type whose class is `made`, on `pdk`, run alone; raises ValueError
    with the error that its type gives instead."""
    (response,) = data_run.answered_alone(made, requests, pdk).values()
    if response.WhichOneof("outcome") != "result":
        raise ValueError(f"{response.id}: {response.error}")
    return unpack(response.result, kind)
