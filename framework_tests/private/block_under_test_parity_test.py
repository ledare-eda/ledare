# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds a spec check pool's Rust `block_under_test_rust.binpb` equal to its
Python `block_under_test.binpb` byte for byte, decoding both with `dut.proto`
on failure to print the first differing field's path and both values."""

from __future__ import annotations

import argparse
import math
import struct
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.spec.dut import dut_pb2


def _same_float(a: float, b: float) -> bool:
    """Bit-exact float comparison (distinguishes -0.0 from +0.0 and checks NaN)."""
    if math.isnan(a) and math.isnan(b):
        return True
    return struct.pack("<d", a) == struct.pack("<d", b)


def _format_value(value: Any) -> str:
    """Concise human-readable representation of a protobuf field value."""
    if isinstance(value, bytes):
        if len(value) > 64:
            return f"bytes(len={len(value)}, head={value[:32].hex()}...)"
        return f"bytes(len={len(value)}, hex={value.hex()})"
    if isinstance(value, Message):
        text = str(value).strip()
        if len(text) > 500:
            return text[:500] + "..."
        return text
    return repr(value)


def _first_scalar_diff(
    field: FieldDescriptor, path: str, py_val: Any, rs_val: Any
) -> str | None:
    if field.cpp_type in (
        FieldDescriptor.CPPTYPE_DOUBLE,
        FieldDescriptor.CPPTYPE_FLOAT,
    ):
        if not _same_float(float(py_val), float(rs_val)):
            return (
                f"{path}: python={py_val!r} (bits={struct.pack('<d', float(py_val)).hex()}) "
                f"!= rust={rs_val!r} (bits={struct.pack('<d', float(rs_val)).hex()})"
            )
        return None
    if py_val != rs_val:
        return f"{path}: python={_format_value(py_val)} != rust={_format_value(rs_val)}"
    return None


def _is_map_field(field: FieldDescriptor) -> bool:
    return (
        field.cpp_type == FieldDescriptor.CPPTYPE_MESSAGE
        and field.message_type is not None
        and field.message_type.GetOptions().map_entry
    )


def first_difference(py_msg: Message, rs_msg: Message, prefix: str = "") -> str | None:
    """Returns a description of the first differing field path and both values,
    walking fields in ascending field-number order, or None if equal."""
    assert py_msg.DESCRIPTOR is not None
    fields = sorted(py_msg.DESCRIPTOR.fields, key=lambda f: f.number)
    for field in fields:
        path = f"{prefix}.{field.name}" if prefix else field.name
        if _is_map_field(field):
            py_map: Any = getattr(py_msg, field.name)
            rs_map: Any = getattr(rs_msg, field.name)
            py_keys = sorted(py_map.keys())
            rs_keys = sorted(rs_map.keys())
            if py_keys != rs_keys:
                return f"{path} (keys): python={py_keys!r} != rust={rs_keys!r}"
            assert field.message_type is not None
            value_field = field.message_type.fields_by_name["value"]
            for key in py_keys:
                entry_path = f"{path}[{key!r}]"
                if value_field.cpp_type == FieldDescriptor.CPPTYPE_MESSAGE:
                    diff = first_difference(py_map[key], rs_map[key], entry_path)
                    if diff is not None:
                        return diff
                else:
                    diff = _first_scalar_diff(
                        value_field, entry_path, py_map[key], rs_map[key]
                    )
                    if diff is not None:
                        return diff
        elif field.is_repeated:
            py_list: Any = getattr(py_msg, field.name)
            rs_list: Any = getattr(rs_msg, field.name)
            if len(py_list) != len(rs_list):
                return (
                    f"{path} (len): python={len(py_list)} != rust={len(rs_list)}\n"
                    f"  python={_format_value(list(py_list)[:3])}\n"
                    f"  rust={_format_value(list(rs_list)[:3])}"
                )
            for idx, (py_item, rs_item) in enumerate(zip(py_list, rs_list)):
                item_path = f"{path}[{idx}]"
                if field.cpp_type == FieldDescriptor.CPPTYPE_MESSAGE:
                    diff = first_difference(py_item, rs_item, item_path)
                    if diff is not None:
                        return diff
                else:
                    diff = _first_scalar_diff(field, item_path, py_item, rs_item)
                    if diff is not None:
                        return diff
        elif field.cpp_type == FieldDescriptor.CPPTYPE_MESSAGE:
            py_has = py_msg.HasField(field.name)
            rs_has = rs_msg.HasField(field.name)
            if py_has != rs_has:
                py_repr = (
                    _format_value(getattr(py_msg, field.name)) if py_has else "<unset>"
                )
                rs_repr = (
                    _format_value(getattr(rs_msg, field.name)) if rs_has else "<unset>"
                )
                return f"{path} (presence): python={py_repr} != rust={rs_repr}"
            if py_has:
                diff = first_difference(
                    getattr(py_msg, field.name),
                    getattr(rs_msg, field.name),
                    path,
                )
                if diff is not None:
                    return diff
        else:
            if field.has_presence:
                py_has = py_msg.HasField(field.name)
                rs_has = rs_msg.HasField(field.name)
                if py_has != rs_has:
                    py_repr = repr(getattr(py_msg, field.name)) if py_has else "<unset>"
                    rs_repr = repr(getattr(rs_msg, field.name)) if rs_has else "<unset>"
                    return f"{path} (presence): python={py_repr} != rust={rs_repr}"
                if not py_has:
                    continue
            diff = _first_scalar_diff(
                field,
                path,
                getattr(py_msg, field.name),
                getattr(rs_msg, field.name),
            )
            if diff is not None:
                return diff
    return None


def _first_byte_diff(py_bytes: bytes, rs_bytes: bytes) -> str:
    limit = min(len(py_bytes), len(rs_bytes))
    offset = limit
    for i in range(limit):
        if py_bytes[i] != rs_bytes[i]:
            offset = i
            break
    start = max(0, offset - 16)
    end = offset + 32
    return (
        f"decoded messages match, but wire bytes differ at offset {offset} "
        f"(python len={len(py_bytes)}, rust len={len(rs_bytes)}):\n"
        f"  python[{start}:{end}]: {py_bytes[start:end].hex()}\n"
        f"  rust  [{start}:{end}]: {rs_bytes[start:end].hex()}"
    )


def _locate_pair(rlocations: Sequence[str]) -> tuple[Path, Path]:
    rf = runfiles.Create()
    assert rf is not None, "runfiles manifest/directory not found"
    py_path: Path | None = None
    rs_path: Path | None = None
    for entry in rlocations:
        resolved = rf.Rlocation(entry)
        assert resolved is not None, f"could not resolve rlocation {entry!r}"
        path = Path(resolved)
        if path.name == "block_under_test.binpb":
            py_path = path
        elif path.name == "block_under_test_rust.binpb":
            rs_path = path
        else:
            raise AssertionError(f"unexpected file in parity pair: {path}")
    assert py_path is not None, f"missing block_under_test.binpb in {rlocations!r}"
    assert rs_path is not None, f"missing block_under_test_rust.binpb in {rlocations!r}"
    return py_path, rs_path


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--pool", required=True)
    parser.add_argument("files", nargs="+")
    args = parser.parse_args(argv)

    py_path, rs_path = _locate_pair(args.files)
    py_bytes = py_path.read_bytes()
    rs_bytes = rs_path.read_bytes()
    if py_bytes == rs_bytes:
        return 0

    py_msg = dut_pb2.BlockUnderTest.FromString(py_bytes)
    rs_msg = dut_pb2.BlockUnderTest.FromString(rs_bytes)
    diff = first_difference(py_msg, rs_msg)
    if diff is None:
        diff = _first_byte_diff(py_bytes, rs_bytes)
    print(f"{args.pool}: BlockUnderTest mismatch:\n{diff}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
