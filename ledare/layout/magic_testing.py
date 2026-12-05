# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Batch Magic for the tests that run its scripts themselves (check_test,
passives_check_test, extraction_rules_test and magic_coupling_test), as
eda.py ran it for the Python extraction until step 11d-2b deleted it
(proposals/done/layout_in_rust.md): `run_magic`, which loads the PDK's rc file or
its parasitic extraction's, a Tcl script that reads a GDS's one top cell
(`load_top_cell`), and a GDS's SHA-256. Programs run Magic by eda.rs."""

from __future__ import annotations

import functools
import hashlib
import os
import subprocess
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.layout.eda import ToolError
from ledare.pdk import manifest_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.toolbox.extraction import config_pb2 as extraction_config_pb2
from ledare.toolbox.lvs import config_pb2 as lvs_config_pb2

# Lines the Tcl scripts print for the tests to parse.
MARK = "LEDARE"

_EXTRACTION_CATALOG_RLOCATION = "ledare/layout/magic_testing_configs_extraction.binpb"
_LVS_CATALOG_RLOCATION = "ledare/layout/magic_testing_configs_lvs.binpb"


def _locate_runfile(rloc: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rloc) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{rloc} is not in the runfiles; depend on //ledare/layout:magic_testing"
        )
    return Path(located)


@functools.cache
def _catalog(rlocation: str) -> manifest_pb2.PdkCatalog:
    path = ledare_runfiles.own_path(rlocation)
    return manifest_pb2.PdkCatalog.FromString(_locate_runfile(path).read_bytes())


def _config_bytes(catalog_rlocation: str, pdk: Pdk) -> bytes:
    catalog = _catalog(catalog_rlocation)
    name = pdk.descriptor.name
    if name not in catalog.manifests:
        known = ", ".join(sorted(catalog.manifests))
        raise FileNotFoundError(
            f"no Magic tool configuration for PDK {name!r} (known: {known})"
        )
    return _locate_runfile(catalog.manifests[name]).read_bytes()


def extraction_config(pdk: Pdk) -> extraction_config_pb2.ExtractionConfig:
    """The configured `ExtractionConfig` (`PdkInfo.extraction.config`) of `pdk`."""
    return extraction_config_pb2.ExtractionConfig.FromString(
        _config_bytes(_EXTRACTION_CATALOG_RLOCATION, pdk)
    )


def lvs_config(pdk: Pdk) -> lvs_config_pb2.LvsConfig:
    """The configured `LvsConfig` (`PdkInfo.lvs.config`) of `pdk`."""
    return lvs_config_pb2.LvsConfig.FromString(
        _config_bytes(_LVS_CATALOG_RLOCATION, pdk)
    )


def _environment(pdk: Pdk) -> dict[str, str]:
    environment = dict(os.environ)
    # The tools' wrappers (Magic's, netgen's and KLayout's) find their files
    # in the runfiles. Tests set RUNFILES_DIR, but `bazel run` doesn't pass it
    # on to subprocesses.
    files = runfiles.Create()
    if files is not None:
        environment.update(files.EnvVars())
    environment["PDK_ROOT"] = str(pdk_lib.root(pdk))
    # Magic reads a GDS cell's date in the local time zone and writes it into
    # the cell's .ext file, which would then differ from machine to machine.
    environment["TZ"] = "UTC"
    return environment


def gds_sha256(gds: Path) -> str:
    """The SHA-256 of the file `gds`, in hex, which ties an LVS report and an
    extracted netlist to the layout they are of."""
    return hashlib.sha256(gds.read_bytes()).hexdigest()


def tcl_string(value: str) -> str:
    """`value` as a Tcl word in braces, which Tcl takes literally."""
    if any(c in value for c in "{}\\\n"):
        raise ValueError(f"cannot quote {value!r} for Tcl")
    return "{" + value + "}"


def _magic(
    magic: Path, pdk: Pdk, script: str, workdir: Path, parasitics: bool = False
) -> subprocess.CompletedProcess[str]:
    """Runs a Tcl script in batch Magic, in `workdir`, which fails unless
    Magic exits successfully. Magic writes its full output to `magic.log` in
    `workdir`, what it prints and then its errors, which it prints apart.
    With `parasitics`, Magic loads the extraction tool's configured rc file
    (`ExtractionConfig.magicrc`); otherwise it loads the LVS tool's configured
    rc file (`LvsConfig.magicrc`)."""
    workdir.mkdir(parents=True, exist_ok=True)
    (workdir / "script.tcl").write_text(script + "\nquit -noprompt\n")
    rc = extraction_config(pdk).magicrc if parasitics else lvs_config(pdk).magicrc
    start = ["-rcfile", str(pdk_lib.root(pdk) / rc)]
    command = [str(magic), "-dnull", "-noconsole", *start, "script.tcl"]
    result = subprocess.run(
        command,
        cwd=workdir,
        env=_environment(pdk),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (workdir / "magic.log").write_text(result.stdout + result.stderr)
    if result.returncode != 0:
        raise ToolError(f"magic failed; see {workdir / 'magic.log'}")
    return result


def _marked(printed: str) -> list[str]:
    """The lines of `printed` starting with "LEDARE ", without that
    prefix."""
    prefix = MARK + " "
    return [
        line[len(prefix) :] for line in printed.splitlines() if line.startswith(prefix)
    ]


def run_magic(
    magic: Path, pdk: Pdk, script: str, workdir: Path, parasitics: bool = False
) -> list[str]:
    """Runs a Tcl script in batch Magic, in `workdir`, with the parasitic
    extraction's tech file if `parasitics` (see `_magic`).

    Returns the lines the script printed starting with "LEDARE ", without that
    prefix. Magic writes its full output to `magic.log` in `workdir`.
    """
    return _marked(_magic(magic, pdk, script, workdir, parasitics).stdout)


def load_top_cell(gds: Path) -> str:
    """Tcl that reads `gds` and loads its single top cell as `cell`."""
    return f"""
gds read {tcl_string(str(gds))}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != "(UNNAMED)"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1}} {{
    puts "{MARK} TOPS $tops"
    quit -noprompt
}}
set cell [lindex $tops 0]
load $cell
puts "{MARK} CELL $cell"
"""


def loaded_cell(lines: list[str], gds: Path) -> str:
    """The cell that `load_top_cell` loaded, from the lines that Magic
    printed (`run_magic`)."""
    for line in lines:
        if line.startswith("TOPS "):
            raise ToolError(f"{gds} must have one top cell, not {line[5:]!r}")
        if line.startswith("CELL "):
            return line[5:]
    raise ToolError(f"magic did not read {gds}")
