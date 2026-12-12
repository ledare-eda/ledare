# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for the test-only PyO3 binding `ledare.sim.waveforms._writer`."""

from __future__ import annotations

import struct
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.sim.waveforms import _writer

_DUMP = own_path("ledare/sim/waveforms/waveforms_dump")


def _dump(path: Path) -> str:
    located = runfiles.Create()
    assert located is not None
    binary = located.Rlocation(_DUMP)
    assert binary is not None, _DUMP
    return subprocess.run(
        [binary, str(path)],
        check=True,
        capture_output=True,
        text=True,
    ).stdout


def _parse_dump(
    printed: str,
) -> tuple[str, bool, int, list[tuple[str, str]], list[list[tuple[int, int]]]]:
    name = ""
    complex_ = False
    points = 0
    vectors: list[tuple[str, str]] = []
    bits: list[list[tuple[int, int]]] = []
    for line in printed.splitlines():
        word, _, rest = line.partition(" ")
        if word == "plot":
            name = rest
        elif word == "complex":
            complex_ = rest == "true"
        elif word == "points":
            points = int(rest)
        elif word == "vector":
            position, kind, vector = rest.split(" ", 2)
            assert int(position) == len(vectors)
            vectors.append((vector, kind))
            bits.append([])
        elif word not in ("first", "last"):
            re, im = rest.split(" ")
            assert int(word) == len(bits[-1])
            bits[-1].append((int(re, 16), int(im, 16)))
    return name, complex_, points, vectors, bits


def _ne_bytes(words: list[int]) -> bytes:
    return b"".join(struct.pack("=Q", word) for word in words)


def _float_bits(value: float) -> int:
    return int(struct.unpack("=Q", struct.pack("=d", value))[0])


class WriterExtensionTest(unittest.TestCase):
    def test_real_plot_preserves_metadata_and_special_bits(self) -> None:
        # +0.0, -0.0, +inf, -inf, quiet NaN with payload, negative quiet NaN,
        # signaling NaN with payload, subnormal.
        special_words = [
            _float_bits(0.0),
            _float_bits(-0.0),
            _float_bits(float("inf")),
            _float_bits(float("-inf")),
            0x7FF8_0000_0000_1234,
            0xFFF8_0000_0000_5678,
            0x7FF0_0000_0000_0042,
            0x0000_0000_0000_0001,
        ]
        sweep_words = [_float_bits(float(i)) for i in range(len(special_words))]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "real.arrow"
            _writer.write_plot(
                path,
                "Transient Analysis",
                False,
                [("time", "time"), ("v(out)", "voltage")],
                [_ne_bytes(sweep_words), _ne_bytes(special_words)],
            )
            name, complex_, points, vectors, bits = _parse_dump(_dump(path))

        self.assertEqual(name, "Transient Analysis")
        self.assertFalse(complex_)
        self.assertEqual(points, len(special_words))
        self.assertEqual(vectors, [("time", "time"), ("v(out)", "voltage")])
        self.assertEqual(bits[0], [(word, 0) for word in sweep_words])
        self.assertEqual(bits[1], [(word, 0) for word in special_words])

    def test_complex_plot_preserves_both_parts_bit_for_bit(self) -> None:
        freq_re = [_float_bits(1.0), _float_bits(10.0), _float_bits(100.0)]
        freq_im = [_float_bits(0.0), _float_bits(-0.0), _float_bits(0.0)]
        out_re = [0x7FF8_0000_0000_00AB, _float_bits(-0.0), _float_bits(float("inf"))]
        out_im = [0x7FF0_0000_0000_00CD, _float_bits(float("-inf")), _float_bits(-1.5)]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ac.arrow"
            _writer.write_plot(
                path,
                "AC Analysis",
                True,
                [("frequency", "frequency"), ("v(out)", "voltage")],
                [
                    _ne_bytes(freq_re),
                    _ne_bytes(freq_im),
                    _ne_bytes(out_re),
                    _ne_bytes(out_im),
                ],
            )
            name, complex_, points, vectors, bits = _parse_dump(_dump(path))

        self.assertEqual(name, "AC Analysis")
        self.assertTrue(complex_)
        self.assertEqual(points, 3)
        self.assertEqual(vectors, [("frequency", "frequency"), ("v(out)", "voltage")])
        self.assertEqual(bits[0], list(zip(freq_re, freq_im, strict=True)))
        self.assertEqual(bits[1], list(zip(out_re, out_im, strict=True)))

    def test_zero_point_plot(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "empty.arrow"
            _writer.write_plot(
                path,
                "Transient Analysis",
                False,
                [("time", "time"), ("v(out)", "voltage")],
                [b"", b""],
            )
            name, complex_, points, vectors, bits = _parse_dump(_dump(path))

        self.assertEqual(name, "Transient Analysis")
        self.assertFalse(complex_)
        self.assertEqual(points, 0)
        self.assertEqual(vectors, [("time", "time"), ("v(out)", "voltage")])
        self.assertEqual(bits, [[], []])

    def test_invalid_inputs_refused_without_creating_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            here = Path(tmp)
            one = struct.pack("=d", 1.0)
            two = struct.pack("=2d", 1.0, 2.0)

            cases = [
                ("no_vectors", "Transient Analysis", False, [], []),
                (
                    "wrong_column_count_real",
                    "Transient Analysis",
                    False,
                    [("time", "time"), ("v(out)", "voltage")],
                    [one],
                ),
                (
                    "wrong_column_count_complex",
                    "AC Analysis",
                    True,
                    [("frequency", "frequency")],
                    [one],
                ),
                (
                    "not_multiple_of_eight",
                    "Transient Analysis",
                    False,
                    [("time", "time")],
                    [b"12345"],
                ),
                (
                    "mismatched_lengths",
                    "Transient Analysis",
                    False,
                    [("time", "time"), ("v(out)", "voltage")],
                    [one, two],
                ),
            ]
            for label, plot_name, is_complex, vectors, columns in cases:
                with self.subTest(label):
                    target = here / f"{label}.arrow"
                    with self.assertRaises(ValueError):
                        _writer.write_plot(
                            target, plot_name, is_complex, vectors, columns
                        )
                    self.assertFalse(target.exists())

    def test_unwritable_path_raises_os_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            missing = Path(tmp) / "missing" / "plot.arrow"
            with self.assertRaises(OSError):
                _writer.write_plot(
                    missing,
                    "Operating Point",
                    False,
                    [("v(out)", "voltage")],
                    [struct.pack("=d", 1.0)],
                )
            self.assertFalse(missing.exists())

    def test_existing_destination_is_refused_without_truncating(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            existing = Path(tmp) / "existing.arrow"
            sentinel = b"mapped plot bytes must not be truncated"
            existing.write_bytes(sentinel)
            with self.assertRaises(FileExistsError):
                _writer.write_plot(
                    existing,
                    "Operating Point",
                    False,
                    [("v(out)", "voltage")],
                    [struct.pack("=d", 1.0)],
                )
            self.assertEqual(existing.read_bytes(), sentinel)

    def test_a_vector_of_no_kind_of_ledares_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "unknown.arrow"
            with self.assertRaisesRegex(ValueError, "no kind of Ledare's"):
                _writer.write_plot(
                    target,
                    "tran",
                    False,
                    [("time", "time"), ("v(out)", "voltage-density")],
                    [struct.pack("=d", 0.0), struct.pack("=d", 1.0)],
                )
            self.assertFalse(target.exists())

    def test_labels_are_ledares(self) -> None:
        """A vector's label as a solve program names it: a voltage's and a
        current's of their paths, the components joined by `/` and each
        escaped but for a dot, and a quantity of no path by its name; a
        voltage of no path is refused."""
        self.assertEqual(
            _writer.label("voltage", ["DUT", "X1", "mid"]), "v(DUT/X1/mid)"
        )
        self.assertEqual(_writer.label("voltage", ["DUT", "R1.b"]), "v(DUT/R1.b)")
        self.assertEqual(_writer.label("voltage", ["DUT", "d[3]"]), r"v(DUT/d\[3\])")
        self.assertEqual(_writer.label("current", ["VIN"]), "i(VIN)")
        self.assertEqual(_writer.label("time", []), "time")
        with self.assertRaises(ValueError):
            _writer.label("voltage", [])


if __name__ == "__main__":
    unittest.main()
