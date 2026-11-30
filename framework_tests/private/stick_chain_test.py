# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the build's actions that draw a block from its stick diagram
(`stick_steps`, ledare/layout/stick/stick_steps.rs, and the rows' step,
ledare/layout/rows/place_rows.rs) read the example diagrams
(stick/*.stk) as the harness does, in each declared variant of their
blocks that they pass in: the front end's step writes the declarations
and the rows' statements that the harness's genrules write, byte for
byte, and the expansion's step, on the rows that the rows' step placed,
writes the text that golden/stick_expansions/ holds.

Each step runs as its action runs it, its program given the action's
arguments, with no block code: the
parameters decoded by the descriptor set that a block on a diagram gets of
its code's protos (`name_parameters_descriptors`), whose message's name
the head of its built parameters gives, and the schematic read from the
circuit that `name_<pdk>_schematic_circuit` wrote; but the single cuts
that the blocks' parameters state, which a block on a diagram states in
the diagram, are cleared first, as the harness leaves them out. The lowering, which the harness's
check tests run and hold to DRC and LVS, isn't run here.

    stick_chain_test --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --stick-steps=<rlocation> --place-rows=<rlocation> --pdk-descriptors=<rlocation>
        --diagram=<block>:<message>:<diagram>:<descriptors>:<pdks> ...
        --variant=<block>:<variant>:<pdk>:<declarations>:<statements>:<parameters.binpb>:<circuit>:<images>:<pdk descriptor> ...
        --golden=<golden/stick_expansions/<variant>_<pdk>.stkexp> ...
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.stick import diagram
from ledare.parameters_pb2 import SingleCuts


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _without_single_cuts(
    parameters: Path, descriptors: Path, message: str, out: Path
) -> Path:
    """The parameters at `parameters` without the single cuts that they
    state, written to `out`: the blocks aren't on Stick yet, and state
    their single cuts in their parameters, which a block on a diagram
    states in the diagram instead, as the harness leaves them out
    (stick_layouts.py), and the actions refuse."""
    found = diagram.parameters_of(
        descriptors,
        message,
        parameters.read_bytes(),
    )
    wanted = SingleCuts.DESCRIPTOR
    descriptor = found.DESCRIPTOR
    assert wanted is not None and descriptor is not None
    for field in descriptor.fields:
        if (
            field.message_type is not None
            and field.message_type.full_name == wanted.full_name
        ):
            found.ClearField(field.name)
    out.write_bytes(found.SerializeToString(deterministic=True))
    return out


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--stick-steps", required=True)
    parser.add_argument("--place-rows", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--spdx-header", required=True)
    parser.add_argument("--diagram", action="append", default=[])
    parser.add_argument("--variant", action="append", default=[])
    parser.add_argument("--golden", action="append", default=[])
    args = parser.parse_args(argv)
    header = _runfile(args.spdx_header).read_text(encoding="utf-8")
    diagrams = {}
    for given in args.diagram:
        block, message, diagram_rloc, descriptors, pdks = given.split(":")
        diagrams[block] = (message, _runfile(diagram_rloc), _runfile(descriptors), pdks)
    goldens = {Path(g).name: _runfile(g) for g in args.golden}
    steps = str(_runfile(args.stick_steps))
    failures: list[str] = []
    compared = 0
    with tempfile.TemporaryDirectory() as directory:
        for given in args.variant:
            block, variant, pdk, *rlocations = given.split(":")
            (
                declared,
                statements,
                parameters,
                circuit,
                images,
                descriptor,
            ) = map(_runfile, rlocations)
            message, diagram_path, descriptors, pdks = diagrams[block]
            work = Path(directory) / f"{variant}_{pdk}"
            work.mkdir()
            text = work / "parameters_message.txtpb"
            text.write_text(f"# proto-message: {message}\n")
            parameters = _without_single_cuts(
                parameters, descriptors, message, work / "parameters.binpb"
            )
            common = [
                f"--block=//blocks/{block}:{variant}",
                f"--variant={variant}",
                f"--pdk={pdk}",
                f"--diagram={diagram_path}",
                f"--descriptors={descriptors}",
                f"--pdks={pdks}",
                f"--pdk-descriptors={_runfile(args.pdk_descriptors)}",
                f"--parameters-text={text}",
                f"--parameters={parameters}",
                f"--circuit-in={circuit}",
                f"--images={images}",
                f"--pdk-descriptor={descriptor}",
            ]
            rows = [
                str(_runfile(args.place_rows)),
                f"--block=//blocks/{block}:{variant}",
                f"--pdk={pdk}",
                f"--diagram={diagram_path}",
                f"--descriptors={descriptors}",
                f"--parameters-text={text}",
                f"--parameters={parameters}",
                f"--circuit={circuit}",
                f"--pdk-descriptor={descriptor}",
                f"--declarations={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                f"--output={work / 'rows.binpb'}",
            ]
            declarations = [
                "declarations",
                *common,
                f"--stick-declarations={_runfile(args.stick_declarations)}",
                f"--output={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
            ]
            expand = [
                "expand",
                *common,
                f"--stick-expand={_runfile(args.stick_expand)}",
                f"--rows={work / 'rows.binpb'}",
                f"--output={work / 'expanded.binpb'}",
                f"--text={work / 'expanded.txt'}",
            ]
            label = f"{variant} on {pdk}"
            if (
                subprocess.run([steps, *declarations], check=False).returncode
                or subprocess.run(rows, check=False).returncode
                or subprocess.run([steps, *expand], check=False).returncode
            ):
                failures.append(f"{label}: a step failed (above)")
                continue
            for name, ours, theirs in (
                ("declarations", work / "declarations.binpb", declared),
                ("rows' statements", work / "statements.binpb", statements),
            ):
                if ours.read_bytes() != theirs.read_bytes():
                    failures.append(f"{label}: its {name} differ from the harness's")
            golden = goldens.get(f"{variant}_{pdk}.stkexp")
            if golden is None:
                failures.append(f"{label}: golden/stick_expansions has no file")
            elif header + (work / "expanded.txt").read_text() != golden.read_text():
                failures.append(
                    f"{label}: its expansion differs from golden/stick_expansions"
                )
            compared += 1
    for failure in failures:
        print(failure)
    print(f"{compared} variants compared, {len(failures)} differences")
    return 1 if failures or not compared else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
