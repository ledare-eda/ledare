# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's tables as the tests read them without PyArrow (proposals/done/looks.md,
step 4): each table printed by the plots' package's `table_dump`, and each
plot's table by its `waveforms_dump`, parsed back into Python's values."""

import struct
import subprocess
from dataclasses import dataclass

from python.runfiles import runfiles


def located(path: str) -> str:
    """The file of the runfiles path `path`."""
    found_runfiles = runfiles.Create()
    assert found_runfiles is not None, "the test's runfiles"
    found = found_runfiles.Rlocation(path)
    assert found, path
    return found


@dataclass
class Table:
    """A table: its schema's metadata, its columns' names and its rows, each
    value as `table_dump` writes it."""

    metadata: dict[str, str]
    columns: list[str]
    rows: list[list[str]]

    def records(self) -> list[dict[str, str]]:
        """Each row, by its columns' names."""
        return [dict(zip(self.columns, row, strict=True)) for row in self.rows]


@dataclass
class Dumps:
    """A look's tables' directory and the two dumps, each a runfiles path."""

    tables: str
    table_dump: str
    waveforms_dump: str

    def table(self, name: str) -> Table:
        """The table `name`, `calls.arrow`, of the tables."""
        out = subprocess.run(
            [located(self.table_dump), f"{located(self.tables)}/{name}"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        found = Table(metadata={}, columns=[], rows=[])
        for line in out.splitlines():
            kind, _, rest = line.partition(" ")
            if kind == "metadata":
                key, _, value = rest.partition(" ")
                found.metadata[key] = value
            elif kind == "column":
                found.columns.append(rest.split(" ")[0])
            elif kind == "row":
                found.rows.append(rest.split("\t"))
        return found

    def plot(self, path: str) -> dict[str, list[float]]:
        """Each vector of the plot at `path` within the tables, by its name,
        its real values."""
        vectors: dict[str, list[float]] = {}
        current: list[float] = []
        for line in self._dumped(path).splitlines():
            parts = line.split(" ")
            if parts[0] == "vector":
                current = vectors.setdefault(parts[3], [])
            elif parts[0].isdigit():
                current.append(struct.unpack(">d", bytes.fromhex(parts[1]))[0])
        return vectors

    def keys(self, path: str) -> dict[str, str]:
        """The keys that the writer of the plot at `path` within the tables
        added to its schema's metadata: a look's block and PDK, and the mark
        of a plot that is cut short (`ledare.waveforms.failed`)."""
        return {
            key: value
            for kind, _, rest in (
                line.partition(" ") for line in self._dumped(path).splitlines()
            )
            if kind == "key"
            for key, _, value in [rest.partition(" ")]
        }

    def kinds(self, path: str) -> dict[str, str]:
        """Each vector of the plot at `path` within the tables, by its name,
        its kind: a bare term's, `voltage` or `current`, or `computed`."""
        return {
            parts[3]: parts[2]
            for parts in (line.split(" ") for line in self._dumped(path).splitlines())
            if parts[0] == "vector"
        }

    def _dumped(self, path: str) -> str:
        """What `waveforms_dump` prints of the plot at `path` within the
        tables."""
        return subprocess.run(
            [located(self.waveforms_dump), f"{located(self.tables)}/{path}"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
