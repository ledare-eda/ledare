# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes what the runner of benches and specs as data reads of a spec
check's block that only Python builds (dut.proto's `BlockUnderTest`;
decisions/specs.md, "What only Python builds of a spec check's block,
..."): the block under test, built from its generator and parameters on
the PDK, or extracted from its layout, with the places of its fingers
from the cells that its layout action drew, and of an extracted block its
units, the scale of Ledare's estimate of each finger's stress
(ledare/spec/dut/block.py, `with_places`, `with_stress`) and the
extraction's typed result, whose cards the deck compiler writes
(`Annotated.extraction`), and of whose cards and fields the block's
places, units, coupling and what its netlist rests on are read
(`extracted.Extracted`);
its parameters and its use's requirements in binary; the PDK's
descriptor; Ledare's estimates of a mismatch that a Monte Carlo sample
deals, of the block's choices (`estimates.dealt`); the coefficients of its
estimates of a finger's stress, by cell, which what ngspice read back is
held to (`stress_estimates.coefficients`); what the check's report records
that only Python makes of the block, in block.py's words: what its netlist
rests on, the estimates of a finger's stress that its fingers take, the
estimates of a mismatch that its samples may rest on, and whether its
generator is deterministic and its extracted fingers can be placed
(`record_resting`, `record_stressed`, `determinism_case`, `places_case`,
`chosen_mismatch`); and the figures that a spec's expressions read beside
the block's messages: its layout's area (`layout_size`), the capacitance
that its extracted wiring couples into each of its sensitive nets, by
aggressor (`coupling`), and the gradients that every spec assumes on the
PDK, from the module that `--process` names, as blocks/process.py states
them.

The runner builds the testbenches that place it (ledare/spec/runner). A
sweep builds a variant's in its own process (`block_under_test`), without
the cases of its code. Its arguments are those of the check's that say what
it builds, with the full name of the requirements' message, which a spec of
data doesn't declare:

    dut --generator=<path> --pdk=sky130A --block=//blocks/ota:ota
        --parameters-file=<path> --requirements-file=<path>
        --requirements-type=blocks.ota.OtaRequirements
        [--descriptors=<path>] [--cells=<path>]
        [--extraction=<path> --lvs=<path>]
        [--taken-estimates=<path> ...] [--process=<module>]
        --out=<path>

Files are named by their paths, as a Bazel action names them, the block's
generator by its generator file's (ledare/block.py); `--extraction` is the
extraction's typed result, a binary `ledare.Extraction`
(ledare/circuit/extraction.proto), of the layout whose LVS report `--lvs`
is (`extracted.of_extraction`). Each
`--taken-estimates` is the block's extraction's file of what it takes of
Ledare's estimates of a kind on the process, a mismatch's and a stress's
(`TakenEstimates`), the names that it declines and its own figures, without
reasons (ledare/taken_estimates.py). A layout
that doesn't pass LVS, or a choice of the block's that names no estimate of
the PDK's, fails it, naming the block, as they fail the check's planning.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Callable, Collection, Mapping, Sequence
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory, symbol_database
from google.protobuf.message import Message

from ledare import child, parameters, taken_estimates
from ledare.circuit import external_spice, extraction_pb2, symmetry
from ledare.layout import cell_pb2, extracted, names, parasitics
from ledare.layout.cell import Cell
from ledare.pdk import estimate_part_pb2, stress_estimates
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut_pb2
from ledare.spec.dut.block import (
    Case,
    determinism_case,
    layout_size,
    mismatch_choices,
    places_case,
    read_cell,
    record_resting,
    record_stressed,
    run_cases,
    with_places,
    with_stress,
)
from ledare.spec.measurements.framework.protocol import fixture_proto

# A descriptor set, a protoc's FileDescriptorSet. (descriptor_pb2 has no
# stubs, so the class comes from its descriptor, and what it holds is Any.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def _message_names(prefix: str, messages: Sequence[Any]) -> list[str]:
    """The full names of `messages`, `DescriptorProto`s, and of those nested
    in them."""
    return [
        name
        for message in messages
        for name in [
            prefix + message.name,
            *_message_names(f"{prefix}{message.name}.", message.nested_type),
        ]
    ]


def requirements_class(
    full_name: str, descriptors: bytes | None = None
) -> type[Message]:
    """The message class of the requirements whose full name is `full_name`.

    Checks the protobuf symbol database first (where the block's code or a
    generated schematic module already imported the defining `_pb2` module);
    when absent and `descriptors` (a serialized `FileDescriptorSet`) is given,
    imports the defining proto's `_pb2` module (as `data_spec._message` does)
    so blocks whose parameters and requirements live in different proto files
    need not import their requirements proto in schematic code. Raises
    ValueError where the message is neither imported nor in `descriptors`."""
    database = symbol_database.Default()
    try:
        found = database.GetSymbol(full_name)
    except KeyError:
        if descriptors is None:
            raise ValueError(
                f"no message {full_name} is imported with the block's code: its "
                "requirements are a message of the block's protos"
            ) from None
        files = _FILE_SET.FromString(descriptors).file
        defining = [
            file.name
            for file in files
            if full_name
            in _message_names(
                f"{file.package}." if file.package else "", file.message_type
            )
        ]
        if not defining:
            raise ValueError(
                f"no message {full_name} is in the block's descriptors: its "
                "requirements are a message of the block's protos"
            ) from None
        importlib.import_module(
            defining[0].removesuffix(".proto").replace("/", ".") + "_pb2"
        )
        found = database.GetSymbol(full_name)
    if not (isinstance(found, type) and issubclass(found, Message)):
        raise ValueError(f"{full_name} is no message")
    return found


def chosen_mismatch(
    estimate: estimate_part_pb2.EstimatePart,
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> spec_report_pb2.ChosenMismatch:
    """The record of `estimate`, Ledare's estimate of a mismatch, and of
    what the block takes of it (`declined`, `overrides`), but its device
    class and the tests whose samples rest on it, which the runner adds
    (ledare/spec/runner, `record_chosen`); dut_test holds it to the records
    that the Python check made of the same estimates."""
    return spec_report_pb2.ChosenMismatch(
        estimate=estimate.name,
        phrase=estimate.phrase,
        firmness=estimates_lib.FIRMNESS[estimate.firmness],
        estimated=estimates_lib.ESTIMATED[estimate.firmness],
        basis=estimates_lib.BASIS[estimate.basis],
        source=estimate.source,
        missing=estimate.missing,
        cell=estimate.mismatch.cell,
        coefficient_percent_um=quantity.value_in(estimate.mismatch.coefficient, "%*um"),
        declined=estimate.name in declined,
        own_percent_um=overrides.get(estimate.name, 0.0),
    )


def gradients(module: str, pdk: str) -> tuple[Quantity, Quantity]:
    """The gradients across the die that every spec assumes on `pdk`, of
    threshold, in V/m, and of current factor, in %/mm, as `module` states
    them, as blocks/process.py does (`THRESHOLD_GRADIENT_V_PER_M` and
    `CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM`, by the PDK's name)."""
    process = importlib.import_module(module)
    return (
        Quantity(value=process.THRESHOLD_GRADIENT_V_PER_M[pdk], unit="V/m"),
        Quantity(
            value=process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[pdk], unit="%/mm"
        ),
    )


def coupling(
    dut: Block,
    pdk: pdk_lib.Pdk,
    net: str,
    *,
    difference: bool = True,
    cards: external_spice.Spice | None = None,
) -> dict[str, float]:
    """The capacitance that `dut`'s extracted wiring couples into `net`, a
    sensitive net of its source schematic, in farads by aggressor.

    A mirrored victim measures C(aggressor, net) - C(aggressor, image),
    what moves the pair apart; with ``difference=False``, C(aggressor,
    net) alone, as a single-ended victim does, what moves the net whether
    or not it moves its image alike, such as a clock's charge into a
    latch's outputs. The victim and its image are excluded as aggressors.
    Before layout, every contribution is zero. Intrinsic device
    capacitances are excluded. Classification supplies no limit or swing:
    the spec states those (`layout().coupling`). The wiring is `cards`, an
    extraction's typed result's (`extracted.Extracted`), where they're
    given, else `dut`'s module's text, parsed.
    """
    source = dut.schematic or dut
    if not source.module.HasField("netlist"):
        raise ValueError("coupling needs the extracted block's source schematic")
    if net not in source.sensitive:
        raise ValueError(f"{source.name}: {net!r} is not a sensitive net")
    modules = {m.name: m for m in source.package.modules}
    image = symmetry.partial(modules, source.name).get(net, net)
    aggressors = sorted(source.aggressors - {net, image})
    if dut.module.HasField("netlist"):
        return dict.fromkeys(aggressors, 0.0)
    spice = (
        cards
        if cards is not None
        else external_spice.parse(
            dut.module.name,
            dut.module.external_spice.spice,
            external_spice.vocabulary(pdk),
        )
    )
    capacitances = parasitics.capacitances(spice, names.flat_nets(source.package))
    return {
        aggressor: capacitances.get(frozenset((aggressor, net)), 0.0)
        - (
            capacitances.get(frozenset((aggressor, image)), 0.0)
            if image != net and difference
            else 0.0
        )
        for aggressor in aggressors
    }


def wiring_coupling(
    dut: Block, pdk: pdk_lib.Pdk, cards: external_spice.Spice | None = None
) -> dict[str, dut_pb2.Coupling]:
    """The capacitance that `dut`'s extracted wiring couples into each
    sensitive net of its source schematic, by aggressor (`coupling`): of a
    mirrored net, less what couples into its image; before layout, 0 of
    each. The wiring is `cards` where they're given (`coupling`)."""
    found: dict[str, dut_pb2.Coupling] = {}
    for net in sorted(dut.sensitive):
        into = dut_pb2.Coupling()
        for aggressor, farads in coupling(dut, pdk, net, cards=cards).items():
            into.aggressors[aggressor].CopyFrom(Quantity(value=farads, unit="F"))
        found[net] = into
    return found


def block_under_test(
    *,
    label: str,
    reference: str,
    generator: Generator[Message],
    parameters: Message,
    requirements: Message,
    pdk: pdk_lib.Pdk,
    schematic: Block,
    dut: Block | extracted.Extracted,
    lvs: lvs_report_pb2.LvsReport | None,
    places: Callable[[], Cell] | None,
    area: Callable[[], Cell] | None,
    coupling: bool,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str],
    overrides: Mapping[str, float],
    process: str | None,
    cases: bool,
) -> dut_pb2.BlockUnderTest:
    """What the runner reads of the block `label`, whose generator,
    `reference`, made `schematic` of `parameters` on `pdk`: `dut`, the
    schematic or the block extracted from its layout, whose LVS report is
    `lvs`, with the places of its fingers, and of an extracted block its
    units, from `places`, the cells that its layout drew, made when asked
    for (`read_cell`, `drawn_cell`), if given, its layout's area from `area`,
    likewise, the wiring's coupling into each of its sensitive nets where
    `coupling`, and Ledare's estimates as the block takes them; a check gives
    its cells for both and asks for the coupling, and a sweep each where its
    tests read it, so that it draws no layout that they don't read;
    with the cases of its code, that its generator is deterministic and
    that its extracted fingers can be placed, where `cases` (a check's, not
    a sweep's). Where `dut` is a block of an extraction's typed result
    (`extracted.of_extraction`), its places, its units, what its netlist
    rests on, its stressed fingers and its coupling are read of the
    message's cards and fields, in place of its module's text and marks,
    and the message is carried beside its module (`Annotated.extraction`),
    whose cards the deck compiler writes."""
    if isinstance(dut, extracted.Extracted):
        of_extraction: extracted.Extracted | None = dut
        dut = dut.block
    else:
        of_extraction = None
    netlist = (
        spec_report_pb2.SpecReport.EXTRACTED
        if lvs is not None
        else spec_report_pb2.SpecReport.SCHEMATIC
    )
    report = spec_report_pb2.SpecReport(
        block=label, pdk=pdk.name, module=dut.name, netlist=netlist, lvs=lvs
    )
    dut = with_stress(
        with_places(
            dut,
            places,
            schematic.package,
            pdk,
            estimated=estimated,
            extracted=of_extraction,
        ),
        pdk,
        stressed,
        declined,
        overrides,
    )
    record_resting(dut, pdk, report, stressed, declined, overrides, of_extraction)
    record_stressed(dut, pdk, report, stressed, declined, overrides, of_extraction)
    found_cases: list[Case] = []
    if cases:
        found_cases.append(
            determinism_case(reference, generator, parameters, pdk, schematic, report)
        )
        if lvs is not None and dut.places is not None:
            found_cases.append(places_case(dut, report))
        run_cases(found_cases, report)
    found = dut_pb2.BlockUnderTest(
        pdk=pdk.descriptor,
        simulation=pdk_lib.simulation_of(pdk),
        facts=pdk_lib.simulator_facts_of(pdk),
        dut=fixture_proto(dut),
        parameters=parameters.SerializeToString(deterministic=True),
        requirements=requirements.SerializeToString(deterministic=True),
        report=report,
        mismatches=[
            chosen_mismatch(estimate, declined, overrides)
            for estimate in sorted(estimated, key=lambda estimate: estimate.name)
        ],
        cases=[
            dut_pb2.BlockCase(name=case.name, test=case.test) for case in found_cases
        ],
        # Its source schematic, which `schematic()` reads before and after
        # layout alike.
        schematic=schematic.package,
    )
    if of_extraction is not None:
        annotated = [
            entry for entry in found.dut.annotated if entry.module == dut.module.name
        ]
        entry = (
            annotated[0]
            if annotated
            else found.dut.annotated.add(module=dut.module.name)
        )
        entry.extraction.CopyFrom(of_extraction.extraction)
    size = layout_size(area)
    if size is not None:
        found.area.CopyFrom(size().area)
        found.width.CopyFrom(size().width)
    if coupling:
        cards = None if of_extraction is None else of_extraction.cards
        for net, into in wiring_coupling(dut, pdk, cards).items():
            found.coupling[net].CopyFrom(into)
    if process:
        threshold, current_factor = gradients(process, pdk.name)
        found.threshold_gradient.CopyFrom(threshold)
        found.current_factor_gradient.CopyFrom(current_factor)
    for dealt in estimates_lib.dealt(
        pdk, estimated, *mismatch_choices(estimated, declined, overrides)
    ):
        estimate = compile_pb2.Estimate(
            name=dealt.name,
            cell=dealt.cell,
            parameter=dealt.parameter,
            parallel=dealt.parallel,
        )
        if dealt.scale is not None:
            estimate.scale = dealt.scale
        found.estimated.append(estimate)
    # As a check's reading holds what its sessions read back (`SpecRun`).
    for name, coefficients in sorted(
        stress_estimates.coefficients(pdk, stressed or None).items()
    ):
        found.cells.add(
            cell=name,
            kvth0=coefficients.kvth0,
            ku0=coefficients.ku0,
            wkvth0=coefficients.wkvth0,
            wku0=coefficients.wku0,
            reference=coefficients.reference,
        )
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--pdk-manifest", required=True)
    parser.add_argument("--mismatch-estimate", action="append", default=[])
    parser.add_argument("--stress-estimate", action="append", default=[])
    parser.add_argument("--block", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--requirements-file", required=True)
    parser.add_argument("--requirements-type", required=True)
    parser.add_argument("--descriptors")
    parser.add_argument("--cells")
    parser.add_argument("--extraction")
    parser.add_argument("--lvs")
    parser.add_argument("--taken-estimates", action="append", default=[])
    parser.add_argument("--process")
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    if bool(args.extraction) != bool(args.lvs):
        parser.error("--extraction and --lvs go together")

    pdk = pdk_lib.from_manifest(Path(args.pdk_manifest))
    estimated = estimates_lib.load(
        pdk, sorted(args.mismatch_estimate), estimate_part_pb2.EstimatePart
    )
    stressed = estimates_lib.load(
        pdk, sorted(args.stress_estimate), estimate_part_pb2.EstimatePart
    )
    try:
        declined, overrides = taken_estimates.read(args.taken_estimates)
        estimates_lib.taken([*estimated, *stressed], declined, overrides)
    except ValueError as error:
        print(f"{args.block} on {pdk.name}: {error}", file=sys.stderr)
        return 1

    generator = child.generator(args.generator)
    params = parameters.read_file(
        Path(args.parameters_file),
        generator.parameters_type,
        args.parameters_file,
    )
    schematic = generator(params, pdk)
    cell = None
    lvs = None
    if args.cells:
        library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
        if library.top != schematic.name:
            raise ValueError(
                f"{args.cells} has the cells of {library.top}, not of the block's "
                f"schematic, {schematic.name}"
            )
        cell = read_cell(library)
    dut: Block | extracted.Extracted = schematic
    if args.extraction:
        lvs = lvs_report_pb2.LvsReport.FromString(Path(args.lvs).read_bytes())
        extraction = extraction_pb2.Extraction.FromString(
            Path(args.extraction).read_bytes()
        )
        try:
            dut = extracted.of_extraction(schematic, extraction, lvs, pdk)
        except extracted.UnverifiedError as error:
            print(
                f"Not simulated: {error}. See {args.block}_{pdk.name}_lvs for "
                "netgen's report.",
                file=sys.stderr,
            )
            return 1
    requirements = parameters.read_file(
        Path(args.requirements_file),
        requirements_class(
            args.requirements_type,
            Path(args.descriptors).read_bytes() if args.descriptors else None,
        ),
        args.requirements_file,
    )
    found = block_under_test(
        label=args.block,
        reference=child.named(args.generator, generator),
        generator=generator,
        parameters=params,
        requirements=requirements,
        pdk=pdk,
        schematic=schematic,
        dut=dut,
        lvs=lvs,
        places=cell,
        area=cell,
        coupling=True,
        estimated=estimated,
        stressed=stressed,
        declined=declined,
        overrides=overrides,
        process=args.process,
        cases=True,
    )
    Path(args.out).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
