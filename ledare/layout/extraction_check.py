# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The extraction of a layout with its parasitics as a sweep and tests run
it: the toolbox's extraction program (toolbox/extraction/extract_main.rs),
the program of a block's `:<block>_<pdk>_extraction` action, run as a
process (signoff/programs.py) in a working directory that the caller keeps,
where Magic's files and logs stay. What the program failed with is raised as
its class and words: a tool's failure as eda.py's ToolError, which the
module's dependency on eda.py lets signoff/programs.py raise again. The
program reads the caller's PDK's descriptor, as it holds it, not the stock
one of its name, and the descriptor's copy of the extraction tool's
configuration (`descriptor_config`), or the rc file that the caller gives."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import programs
from ledare.toolbox.extraction import config_pb2

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path("ledare/toolbox/extraction/extract_program")


def descriptor_config(pdk: pdk_lib.Pdk) -> config_pb2.ExtractionConfig:
    """The extraction tool's configuration as `pdk`'s descriptor names it
    still: its `extraction_magicrc`, else its `magicrc`, which
    //ledare/toolbox/extraction:descriptor_agreement_test holds to each
    PDK's extraction tool's configuration while the descriptor keeps them
    (proposals/pdk_packages.md, step 3)."""
    verification = pdk.descriptor.verification
    return config_pb2.ExtractionConfig(
        magicrc=verification.extraction_magicrc or verification.magicrc
    )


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
    with the rc file of the descriptor's copy of the extraction tool's
    configuration (`descriptor_config`), relative to the PDK's root, or with
    `magicrc` where it is given, an rc file by its own path, anywhere, as a
    test that loads a changed copy of the PDK's gives it, which the
    program takes as `--magicrc` and no extraction's action does. Returns the
    netlist, `extracted.spice` in `workdir`."""
    workdir.mkdir(parents=True, exist_ok=True)
    arguments = [
        "--gds={gds}",
        "--descriptor={descriptor}",
        "--pdk-root={pdk_root}",
        "--magic={magic}",
        "--workdir={workdir}",
        "--out={out}",
    ]
    inputs: dict[str, bytes | Path] = {
        "gds": gds,
        "descriptor": pdk.descriptor.SerializeToString(),
        "pdk_root": pdk_lib.root(pdk),
        "magic": magic,
        "workdir": workdir,
    }
    if magicrc is None:
        arguments.append("--config={config}")
        inputs["config"] = descriptor_config(pdk).SerializeToString()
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
    programs.run(PROGRAM, arguments, inputs, ["out"])
    return workdir / "extracted.spice"
