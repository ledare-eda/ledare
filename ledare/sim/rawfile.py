# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reads ngspice's binary raw files.

A raw file holds one or more plots. Each plot has an ASCII header that names
its variables, followed by the data: for every point, one float64 per variable,
or two (real and imaginary parts) if the plot is complex.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
import numpy.typing as npt


class RawFileError(ValueError):
    """A raw file that cannot be read."""


@dataclass(frozen=True)
class Plot:
    name: str
    # Variable name (lower case, as ngspice writes it) to values per point.
    vectors: dict[str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]]
    # Names in file order. The first is the independent variable, if any.
    variables: list[str]


def _read_header(data: bytes, offset: int) -> tuple[dict[str, str], list[str], int]:
    fields: dict[str, str] = {}
    variables: list[str] = []
    in_variables = False
    while True:
        end = data.find(b"\n", offset)
        if end < 0:
            raise RawFileError("unterminated header")
        line = data[offset:end].decode("ascii", errors="replace")
        offset = end + 1
        if line.startswith("Binary:"):
            return fields, variables, offset
        if line.startswith("Values:"):
            raise RawFileError("ASCII raw files are not supported")
        if in_variables and line.startswith(("\t", " ")):
            parts = line.split()
            if len(parts) < 2:
                raise RawFileError(f"bad variable line {line!r}")
            variables.append(parts[1].lower())
            continue
        in_variables = False
        key, _, value = line.partition(":")
        fields[key.strip()] = value.strip()
        if key.strip() == "Variables":
            in_variables = True


def read(data: bytes) -> list[Plot]:
    """Parses the contents of a binary raw file."""
    plots: list[Plot] = []
    offset = 0
    while offset < len(data):
        if not data[offset:].strip():
            break
        fields, variables, offset = _read_header(data, offset)
        try:
            count = int(fields["No. Variables"])
            points = int(fields["No. Points"])
        except (KeyError, ValueError) as error:
            raise RawFileError(f"bad header: {fields}") from error
        if len(variables) != count:
            raise RawFileError(f"expected {count} variables, found {len(variables)}")
        complex_data = "complex" in fields.get("Flags", "")
        values_per_point = count * (2 if complex_data else 1)
        size = points * values_per_point * 8
        if offset + size > len(data):
            raise RawFileError("truncated data")
        array = np.frombuffer(
            data, dtype="<f8", count=points * values_per_point, offset=offset
        )
        offset += size
        table = array.reshape(points, values_per_point)
        vectors: dict[str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]] = {}
        for index, name in enumerate(variables):
            if complex_data:
                vectors[name] = table[:, 2 * index] + 1j * table[:, 2 * index + 1]
            else:
                vectors[name] = table[:, index].copy()
        plots.append(Plot(fields.get("Plotname", ""), vectors, variables))
    return plots
