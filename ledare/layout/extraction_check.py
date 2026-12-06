# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The extraction of a layout with its parasitics as a sweep and tests run
it: the toolbox's extraction program (toolbox/extraction/extract_main.rs),
the program of a block's `:<block>_<pdk>_extraction` action, run as a
process (signoff/programs.py) in a working directory that the caller keeps,
where Magic's files and logs stay. What the program failed with is raised as
its class and words: a tool's failure as eda.py's ToolError, which the
module's dependency on eda.py lets signoff/programs.py raise again. The
program reads the caller's PDK's descriptor and its simulator's
configuration, as it holds them, not the stock ones of its name, and the
PDK's extraction tool's configuration (`PdkInfo.extraction.config`, as
magic_testing.py gives it), or the rc file that the caller gives."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, magic_testing
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import programs

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path("ledare/toolbox/extraction/extract_program")


def extract_parasitics(
    magic: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    workdir: Path,
    schematic: circuit_pb2.Package | None = None,
    cells: cell_pb2.Library | None = None,
    dummies: Mapping[str, Sequence[circuit_pb2.Device]] | None = None,
    magicrc: Path | None = None,
) -> Path:
    """Extracts the top cell of `gds` with its parasitic capacitances and
    its wires' resistance, flat, with the net names of the `schematic` that
    it is of, checked against it where one is given, in `workdir`, as the
    extraction's action extracts it: the MIM capacitors that the layout's
    `cells` turn a quarter, read of them, none without them; and the
    dummies by module that `dummies` gives (`dummies.by_module`), where it
    is given, else those that the `cells` report, else none. Magic starts
    with the rc file of the PDK's extraction tool's configuration
    (`magic_testing.extraction_config`), relative to the PDK's root, or with
    `magicrc` where it is given, an rc file by its own path, anywhere, as a
    test that loads a changed copy of the PDK's gives it, which the
    program takes as `--magicrc` and no extraction's action does. Returns the
    extraction's typed result, written to `extraction.binpb` in `workdir`, a
    binary `ledare.Extraction`."""
    workdir.mkdir(parents=True, exist_ok=True)
    arguments = [
        "--gds={gds}",
        "--descriptor={descriptor}",
        "--spice-card-format={spice_card_format}",
        "--pdk-root={pdk_root}",
        "--magic={magic}",
        "--workdir={workdir}",
        "--extraction={extraction}",
    ]
    inputs: dict[str, bytes | Path] = {
        "gds": gds,
        "descriptor": pdk.descriptor.SerializeToString(),
        "spice_card_format": pdk_lib.spice_card_format_path(pdk),
        "pdk_root": pdk_lib.root(pdk),
        "magic": magic,
        "workdir": workdir,
    }
    if magicrc is None:
        arguments.append("--config={config}")
        inputs["config"] = magic_testing.extraction_config(pdk).SerializeToString()
    else:
        arguments.append("--magicrc={magicrc}")
        inputs["magicrc"] = magicrc
    if schematic is not None:
        arguments.append("--circuit={circuit}")
        inputs["circuit"] = schematic.SerializeToString()
    if cells is not None:
        arguments.append("--cells={cells}")
        inputs["cells"] = cells.SerializeToString()
    if dummies is not None:
        # A library of the modules' cells, each with its dummies alone, as
        # the program reads a cells' library's dummies.
        stated = cell_pb2.Library()
        for module, devices in dummies.items():
            stated.cells.add(name=module).geometry.dummies.extend(devices)
        arguments.append("--dummies={dummies}")
        inputs["dummies"] = stated.SerializeToString(deterministic=True)
    written = workdir / "extraction.binpb"
    written.write_bytes(
        programs.run(PROGRAM, arguments, inputs, ["extraction"])["extraction"]
    )
    return written
