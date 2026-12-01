# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""ngspice's binary raw files read by Ledare's tests themselves, as an
oracle of the crate raw_plot (raw_plot.rs) and the runner's decoder, which
read them for Ledare: each plot's header, its name and the names of its
variables, in lower case, as ngspice writes them in either; and its values,
a float64 of each variable at each point, or two, its real and its imaginary
part, where the plot's flags say that it is complex.

Each value is unpacked from its own offset in the data, and a complex
value's two parts are assigned as the file holds them, so that a signed
zero, an infinity or a NaN of either part is the file's, whatever another
reader's arithmetic would make of it. Test-only, and apart from both readers
that it holds, so that a fault of theirs isn't its own."""

from __future__ import annotations

import struct
from dataclasses import dataclass

import numpy as np
import numpy.typing as npt

_DOUBLE = struct.Struct("<d")


@dataclass(frozen=True)
class Plot:
    """One plot: its name, its variables' names in the file's order, the
    first the sweep, and each variable's values by its name, of a name that
    two variables share the later's."""

    name: str
    variables: list[str]
    vectors: dict[str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]]


def _header(raw: bytes, start: int) -> tuple[dict[str, str], list[str], int]:
    """The fields and the variables' names of the header that begins at
    `start`, and where its data begins: after its line `Binary:`."""
    fields: dict[str, str] = {}
    names: list[str] = []
    at = start
    in_variables = False
    while True:
        end = raw.index(b"\n", at)
        line = raw[at:end].decode("ascii")
        at = end + 1
        if line == "Binary:":
            return fields, names, at
        if in_variables and line[:1] in ("\t", " "):
            # "\t<index>\t<name>\t<kind>"
            names.append(line.split()[1].lower())
            continue
        key, colon, value = line.partition(":")
        assert colon, f"a header's line {line!r} has no field"
        fields[key.strip()] = value.strip()
        in_variables = key.strip() == "Variables"


def plots(raw: bytes) -> list[Plot]:
    """Each plot of the binary raw file `raw`, in its order."""
    found: list[Plot] = []
    at = 0
    while raw[at:].strip():
        fields, names, at = _header(raw, at)
        assert len(names) == int(fields["No. Variables"]), fields
        points = int(fields["No. Points"])
        complex_ = "complex" in fields.get("Flags", "")
        # Each point holds every variable's value: one double, or two.
        doubles = 2 if complex_ else 1
        stride = len(names) * doubles * _DOUBLE.size
        vectors: dict[str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]] = {}
        for k, name in enumerate(names):
            offsets = [
                at + p * stride + k * doubles * _DOUBLE.size for p in range(points)
            ]
            real = np.array(
                [_DOUBLE.unpack_from(raw, o)[0] for o in offsets], dtype=np.float64
            )
            if complex_:
                values = np.empty(points, dtype=np.complex128)
                values.real = real
                values.imag = np.array(
                    [_DOUBLE.unpack_from(raw, o + _DOUBLE.size)[0] for o in offsets],
                    dtype=np.float64,
                )
                vectors[name] = values
            else:
                vectors[name] = real
        at += points * stride
        assert at <= len(raw), "a plot's data ends past its file"
        found.append(Plot(fields.get("Plotname", ""), names, vectors))
    return found
