# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes a textproto parameter file with length fields read from a PDK descriptor.

Used by `pdk_parameters_files` (pdk_parameters.bzl) so `.schi.star` test
fixtures take PDK-derived lengths (such as a device class's minimum channel
length) through their parameters rather than hardcoding per-PDK numbers.

Usage:

    pdk_parameters --pdk-descriptor=<pdk.binpb>
                   --field=<field_name>=<spec> [--field=...]
                   [--base=<base.txtpb>]
                   --out=<out.txtpb>

Each `<spec>` names a length in nanometers from the PDK descriptor:

    grid
    device.<class>.min_length | min_width
    device.<class>.nmos.min_length | min_width
    device.<class>.pmos.min_length | min_width
    resistor.<class>.min_length | min_width | fixed_width
    capacitor.<class>.min_length | min_width
    diode.<class>.min_length | min_width
"""

from __future__ import annotations

import argparse
import re
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

_FIELD_NAME_RE = re.compile(r"\A[a-zA-Z_][a-zA-Z0-9_]*\Z")


def load_pdk(path: Path) -> pdk_lib.Pdk:
    """Loads a compiled `ledare.Pdk` descriptor from `path`."""
    descriptor = pdk_pb2.Pdk()
    descriptor.ParseFromString(path.read_bytes())
    return pdk_lib.Pdk(descriptor)


def resolve_nm(pdk: pdk_lib.Pdk, spec: str) -> int:
    """Resolves a PDK length spec to whole nanometers."""
    parts = spec.split(".")
    if parts == ["grid"]:
        return pdk.grid_nm
    if len(parts) == 3:
        kind, class_name, prop = parts
        if kind == "device":
            device_class = pdk.device_class(class_name)
            if prop == "min_length":
                return device_class.min_length_nm
            if prop == "min_width":
                return device_class.min_width_nm
        elif kind == "resistor":
            desc = pdk.resistor_class(class_name).descriptor
            if prop == "min_length":
                return desc.min_length_nm
            if prop == "min_width":
                return desc.min_width_nm
            if prop == "fixed_width":
                if not desc.fixed_width_nm:
                    raise ValueError(
                        f"{pdk.name} resistor class {class_name!r} has no fixed width"
                    )
                return desc.fixed_width_nm
        elif kind == "capacitor":
            desc = pdk.capacitor_class(class_name).descriptor
            if prop == "min_length":
                return desc.min_length_nm
            if prop == "min_width":
                return desc.min_width_nm
        elif kind == "diode":
            desc = pdk.diode_class(class_name).descriptor
            if prop == "min_length":
                return desc.min_length_nm
            if prop == "min_width":
                return desc.min_width_nm
    if len(parts) == 4 and parts[0] == "device" and parts[2] in ("nmos", "pmos"):
        _, class_name, polarity, prop = parts
        device_desc = pdk.device_class(class_name).descriptor
        cell = device_desc.nmos if polarity == "nmos" else device_desc.pmos
        if prop == "min_length":
            return cell.min_length_nm
        if prop == "min_width":
            return cell.min_finger_width_nm
    raise ValueError(f"unknown PDK length spec {spec!r}")


def parse_fields(entries: Sequence[str]) -> list[tuple[str, str]]:
    """Parses `--field=<name>=<spec>` arguments, checking names and duplicates."""
    seen: set[str] = set()
    parsed: list[tuple[str, str]] = []
    for entry in entries:
        field_name, sep, spec = entry.partition("=")
        if not sep or not field_name or not spec:
            raise ValueError(f"invalid --field {entry!r}; expected <field_name>=<spec>")
        if not _FIELD_NAME_RE.fullmatch(field_name):
            raise ValueError(f"invalid parameter field name {field_name!r}")
        if field_name in seen:
            raise ValueError(f"duplicate --field {field_name!r}")
        seen.add(field_name)
        parsed.append((field_name, spec))
    return parsed


def render_textproto(
    pdk: pdk_lib.Pdk,
    fields: Sequence[tuple[str, str]],
    base_text: str | None = None,
) -> str:
    """Renders the parameter textproto, preserving `base_text` if given."""
    lines: list[str] = []
    if base_text is not None:
        stripped = base_text.rstrip("\n")
        if stripped:
            lines.append(stripped)
    else:
        lines.append(f"# Generated from {pdk.name}'s descriptor.")
    for field_name, spec in sorted(fields, key=lambda item: item[0]):
        value_nm = resolve_nm(pdk, spec)
        lines.append(f"{field_name} {{ nm: {value_nm} }}")
    return "\n".join(lines) + "\n"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pdk-descriptor", type=Path, required=True)
    parser.add_argument("--field", action="append", default=[], required=True)
    parser.add_argument("--base", type=Path, default=None)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)

    pdk = load_pdk(args.pdk_descriptor)
    fields = parse_fields(args.field)
    base_text = args.base.read_text(encoding="utf-8") if args.base else None
    args.out.write_text(render_textproto(pdk, fields, base_text), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
