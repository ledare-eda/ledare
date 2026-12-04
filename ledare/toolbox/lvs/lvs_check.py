# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""LVS of a block's layout against its schematic as a sweep and tests run
it: LVS's program (lvs_main.rs, of the crate `lvs`, lvs.rs), the program of
a block's `:<block>_<pdk>_lvs_report` action, run as a process
(signoff/programs.py) in a working directory that the caller keeps, where
the tools' logs and netgen's report stay (`lvs_report`); and Magic's
netlist of a layout for LVS, which tests read (`extract`). What the program
failed with is raised as its class and words: a tool's failure as
eda.py's ToolError, which the module's dependency on eda.py lets
signoff/programs.py raise again. The program reads the caller's PDK's
descriptor, as it holds it, not the stock one of its name, and Magic's rc
file and netgen's setup file from the caller's `LvsConfig` (or from the
descriptor's copy of it, `descriptor_config`, when omitted). A module of its
own, which loads LVS's report alone and none of the other checks' code, so
that a change to another check's report or code reruns no LVS
(decisions/signoff.md, "A report is in a file that only its readers load"),
nor the schematic, the netlister or the extraction with parasitics, which
verified.py runs after it (`extract_verified`).
"""

from __future__ import annotations

from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import programs
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.lvs import config_pb2

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path("ledare/toolbox/lvs/lvs_program")


def descriptor_config(pdk: pdk_lib.Pdk) -> config_pb2.LvsConfig:
    """The LVS tool's configuration as `pdk`'s descriptor names it still: its
    `magicrc` and `netgen_setup`, which
    //ledare/toolbox/lvs:descriptor_agreement_test holds to each PDK's LVS
    tool's configuration while the descriptor keeps them
    (proposals/pdk_packages.md, step 3)."""
    verification = pdk.descriptor.verification
    return config_pb2.LvsConfig(
        magicrc=verification.magicrc,
        netgen_setup=verification.netgen_setup,
    )


def _config_input(
    pdk: pdk_lib.Pdk, config: Path | config_pb2.LvsConfig | None
) -> Path | bytes:
    if config is None:
        return descriptor_config(pdk).SerializeToString()
    if isinstance(config, Path):
        return config
    return config.SerializeToString()


def lvs_report(
    magic: Path,
    netgen: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    spice: Path,
    workdir: Path,
    *,
    config: Path | config_pb2.LvsConfig | None = None,
) -> lvs_report_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`: by netgen, and the MIM capacitors' sizes, which
    netgen takes for black boxes, in each cell's frame by Ledare's own
    reading, whose differences fail the sizes too. netgen's report is
    `lvs.report` in `workdir`."""
    found = programs.run(
        PROGRAM,
        [
            "report",
            "--gds={gds}",
            "--spice={spice}",
            "--descriptor={descriptor}",
            "--pdk-root={pdk_root}",
            "--config={config}",
            "--magic={magic}",
            "--netgen={netgen}",
            "--workdir={workdir}",
            "--report={report}",
            "--netgen_report={netgen_report}",
        ],
        {
            "gds": gds,
            "spice": spice,
            "descriptor": pdk.descriptor.SerializeToString(),
            "pdk_root": pdk_lib.root(pdk),
            "config": _config_input(pdk, config),
            "magic": magic,
            "netgen": netgen,
            "workdir": workdir,
        },
        ["report", "netgen_report"],
    )
    return lvs_report_pb2.LvsReport.FromString(found["report"])


def extract(
    magic: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    workdir: Path,
    *,
    config: Path | config_pb2.LvsConfig | None = None,
) -> Path:
    """Extracts the top cell of `gds` as a netlist for LVS, in `workdir`, as
    LVS compares it: its file, `extracted.spice` there."""
    programs.run(
        PROGRAM,
        [
            "extract",
            "--gds={gds}",
            "--descriptor={descriptor}",
            "--pdk-root={pdk_root}",
            "--config={config}",
            "--magic={magic}",
            "--workdir={workdir}",
        ],
        {
            "gds": gds,
            "descriptor": pdk.descriptor.SerializeToString(),
            "pdk_root": pdk_lib.root(pdk),
            "config": _config_input(pdk, config),
            "magic": magic,
            "workdir": workdir,
        },
        [],
    )
    return workdir / "extracted.spice"
