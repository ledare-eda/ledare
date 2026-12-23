# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables as PyArrow tables (proposals/done/looks.md, step 5; "PyArrow"),
for a project's own Python targets and for the scripts that a look's
`<name>_python` runs: `calls.arrow`, `figures.arrow`, `plots.arrow` and
`devices.arrow`, and each plot's table, `plots/<n>.arrow`, as `plots.arrow`'s
`file` names it.

Each file is mapped, not copied, as Ledare's own readers map a plot, so a
table's columns are views of the file. What a calculator does with a column
is numpy's: `table["time"].to_numpy()`.

    from ledare.spec.look.tables import open_tables

    tables = open_tables(sys.argv[1])
    for row in tables.plots.to_pylist():
        plot = tables.plot(row["file"])
"""

import os
from dataclasses import dataclass
from pathlib import Path

import pyarrow as pa
import pyarrow.ipc as ipc

# The metadata keys of the tables' schemas and of their fields: the block's
# label, the PDK and, where `pex` reduced the extracted wiring, how far, of
# `calls.arrow`, `figures.arrow`, `plots.arrow` and `devices.arrow`; and a
# field's unit, of a plot's column and of a quantity's column of
# `calls.arrow`.
BLOCK = b"ledare.look.block"
PDK = b"ledare.look.pdk"
WIRING = b"ledare.look.wiring"
UNIT = b"ledare.waveforms.unit"


def read_table(path: str | os.PathLike[str]) -> pa.Table:
    """The Arrow IPC file at `path`, mapped, as one table."""
    with pa.memory_map(str(path)) as source:
        return ipc.open_file(source).read_all()


def unit(table: pa.Table, column: str) -> str | None:
    """The unit that `table`'s field `column` states, as `V` or `s`; none
    where it states none, as a string's column."""
    metadata = table.schema.field(column).metadata or {}
    found = metadata.get(UNIT)
    return found.decode() if found is not None else None


@dataclass(frozen=True)
class Tables:
    """A look's tables, `<name>`, the directory that its target builds."""

    directory: Path
    # A row for each call that a query exports: its query, its id, its pool
    # and its netlist, its test and its measure, its condition as written
    # and as simulated, its seed and its status, `measured`, `refused`,
    # `aborted` or `failed after`, with its error, and of a failure the log's
    # tail and of `failed after` the plot of the abort that it followed
    # (proposals/done/looks.md, step 11); and of a look with a wiring ablation
    # its case, `wiring_ablation`, and the capacitance that the case takes out,
    # `wiring_ablation_capacitance`, null of any other call.
    calls: pa.Table
    # A row for each field of each call's result, as its measurement type
    # extracted it.
    figures: pa.Table
    # A row for each plot of each call: its stage, its simulation and the
    # name that the simulation's type gave it, null where it gave none
    # (proposals/done/looks.md, step 10), its analysis and its role, its seed,
    # its session, its rows, what became of its analysis, `completed`,
    # `aborted` or `failed after` (step 11), and its file;
    # of a query of the bias point, each simulation's capture, of role
    # `capture` and no analysis, and whether its operating point was found,
    # `solved` (`solved`, below).
    plots: pa.Table
    # A row for each quantity of each device that each capture of a query of
    # the bias point lists: its call, stage, simulation and seed, the device
    # by its schematic path where it is the block's, its card, piece and
    # class, and the quantity, its value and its unit (proposals/done/looks.md,
    # step 6). No row of a look without such a query.
    devices: pa.Table

    @property
    def block(self) -> str:
        """The label of the block that the look reads."""
        return _metadata(self.calls, BLOCK)

    @property
    def pdk(self) -> str:
        """The PDK that the look reads the block on."""
        return _metadata(self.calls, PDK)

    @property
    def wiring(self) -> str | None:
        """How far the block's `pex` reduced the wiring of the extracted
        netlist that the look reads, or the blocks that its `pex_overrides`
        give an extraction; None of a block that states neither."""
        found = (self.calls.schema.metadata or {}).get(WIRING)
        return found.decode() if found is not None else None

    def plot(self, file: str) -> pa.Table:
        """The plot's table `file`, as `plots.arrow`'s `file` names it,
        `plots/0.arrow`: its axis, where it has one, then each column."""
        if not file or Path(file).is_absolute() or ".." in Path(file).parts:
            raise ValueError(f"{file!r} is not a plot's file within the tables")
        return read_table(self.directory / file)

    def plots_of(
        self, query: str, call: str
    ) -> list[tuple[dict[str, object], pa.Table | None]]:
        """Each plot of the call `call` of the query `query`, in the order
        of `plots.arrow`: its row, and its table, none of a plot without a
        file, a noise analysis's or a query's without columns."""
        found = []
        for row in self.plots.to_pylist():
            if row["query"] == query and row["call"] == call:
                file = row["file"]
                found.append((row, self.plot(file) if file else None))
        return found


def solved(row: dict[str, object]) -> bool | None:
    """Of `row`, a row of `plots.arrow`, whether its capture's operating
    point was found, as its `solved` column holds 1 or 0; none of an
    analysis's plot, where it is null. A capture that wasn't found holds NaN
    in each column of its table, a placeholder, as a plot's table holds no
    null, and lists no device."""
    found = row.get("solved")
    if found is None:
        return None
    if found not in (0, 1):
        raise ValueError(f"a row of plots.arrow whose solved is {found!r}, not 0 or 1")
    return found == 1


def _metadata(table: pa.Table, key: bytes) -> str:
    """The value of `table`'s schema's metadata `key`."""
    metadata = table.schema.metadata or {}
    if key not in metadata:
        raise ValueError(f"the table states no {key.decode()}")
    return metadata[key].decode()


def open_tables(directory: str | os.PathLike[str]) -> Tables:
    """The tables of a look in `directory`, the directory that its target,
    `<name>`, builds."""
    path = Path(directory)
    if not (path / "calls.arrow").is_file():
        raise FileNotFoundError(f"{path} holds no look's tables: it has no calls.arrow")
    return Tables(
        directory=path,
        calls=read_table(path / "calls.arrow"),
        figures=read_table(path / "figures.arrow"),
        plots=read_table(path / "plots.arrow"),
        devices=read_table(path / "devices.arrow"),
    )


def open_runfile(path: str) -> Tables:
    """The tables of a look at the runfiles path `path`, as a target's
    `$(rlocationpath :<name>)` gives it, in a test's or a binary's runfiles."""
    from python.runfiles import runfiles  # noqa: PLC0415

    found_runfiles = runfiles.Create()
    found = found_runfiles.Rlocation(path) if found_runfiles is not None else None
    if not found:
        raise FileNotFoundError(f"{path} is in no runfiles")
    return open_tables(found)
