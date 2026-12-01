# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests numpy.rs, the crate `signoff_numpy`, against NumPy itself: its sum,
maximum, max and argmax of seeded waveforms, its arithmetic of two values of many lengths, of values
across decades, of zeros of either sign and of NaNs with payloads, each
the bits that NumPy gives, on the NumPy that requirements_lock.txt pins
and on the machine that runs the test. A test that fails where NumPy is
another version, or reduces in other blocks, so that an upgrade that could
move a check's bits is seen here first. NumPy's max is its AVX-512
kernel's only where the CPU has AVX512_SKX, and its sum keeps numpy.rs's
NaN of two only where it has AVX2, which numpy.rs reproduces: on another,
the test skips those bits, which the bit-written Rust test
(numpy_tests.rs) holds there too, and holds the rest, which doesn't
depend on the CPU's vectors."""

from __future__ import annotations

import importlib
import itertools
import math
import platform
import struct
import unittest

import numpy as np

from ledare.signoff import _numpy

# The NumPy whose orders numpy.rs reproduces.
PINNED = "1.26.4"

_FEATURES = importlib.import_module("numpy.core._multiarray_umath").__cpu_features__

# Whether NumPy reduces a maximum by its AVX-512 kernel here, whose lanes
# numpy.rs reproduces: NumPy 1.26.4's minmax loops are dispatched for
# AVX512_SKX, then AVX2, whose four lanes give another sign of a zero and
# NaN's bits.
AVX512 = bool(_FEATURES.get("AVX512_SKX"))

# Whether NumPy's sum, of two NaNs, keeps the one that numpy.rs keeps: its
# code for AVX2 and for AVX-512 alike, not its baseline's, whose adds take
# their operands in another order. A sum of one NaN, its argmax and its
# element-wise maximum are the same on each.
AVX2 = bool(_FEATURES.get("AVX2"))

# Whether NumPy runs its x86 loops here, whose element-wise maximum numpy.rs
# reproduces on every machine, as the reports' bits are the build's on any
# CPU. Elsewhere, as on arm64, whose NEON maximum gives +0.0 of either
# order of two zeros where x86 keeps the second, the test holds numpy.rs to
# x86's (`_x86_maximum`) and not to the machine's NumPy.
X86 = bool(_FEATURES.get("SSE2"))

# NaNs of each sign, quiet and signaling, whose payloads tell them apart.
PAYLOADS = (
    0x7FF8000000000123,
    0xFFF8000000000456,
    0x7FF0000000000789,
    0xFFF0000000000ABC,
)

LENGTHS = (
    *range(1, 140),
    255,
    256,
    257,
    1000,
    8191,
    8192,
    8193,
    8200,
    8256,
    8257,
    16384,
    16385,
    16449,
    20000,
)


def _bits(value: float) -> int:
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def _nan(bits: int) -> float:
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


def _x86_maximum(a: float, b: float) -> float:
    """NumPy's element-wise maximum of two doubles as its x86 loops give it,
    `(a > b || isnan(a)) ? a : b`: the second of two equal, so -0.0 of
    (0.0, -0.0), and a NaN of the first, else of the second, as it is."""
    return a if a > b or math.isnan(a) else b


# The NaN that x86 gives of an invalid operation of two operands that
# aren't NaN, `inf - inf`, `0 * inf` or `0 / 0`, its sign bit set, which
# numpy.rs gives on every CPU, where arm64's has the bit clear.
X86_INVALID = 0xFFF8000000000000


def _x86_arithmetic(a: float, b: float, ieee: float) -> float:
    """A sum, difference, product or quotient of `a` and `b` as x86's SSE
    gives it, written out (Intel's manual, volume 1, table 4-7), given
    `ieee`, the machine's result: the first operand where it is a NaN, else
    the second where it is, either quieted, its payload kept; else x86's NaN
    where the machine's is a NaN; else the machine's, which IEEE's is on
    every CPU."""
    for operand in (a, b):
        if math.isnan(operand):
            return _nan(_bits(operand) | 0x0008000000000000)
    if math.isnan(ieee):
        return _nan(X86_INVALID)
    return ieee


def _maximum_of(a: float, b: float, numpy: float) -> float:
    """What numpy.rs's maximum of `a` and `b` must be: x86 NumPy's, which
    is `numpy`, the machine's NumPy's, where the machine is x86."""
    return numpy if X86 else _x86_maximum(a, b)


def _waveforms(rng: np.random.Generator, n: int) -> list[np.ndarray]:
    """Waveforms of `n` values: of either sign across decades; with zeros
    of either sign among negative values; all zeros; and with a NaN of a
    payload, positive or negative, beside a zero."""
    found = [
        rng.standard_normal(n) * 10.0 ** rng.integers(-12, 12, n),
        np.concatenate([[1.0], np.full(n - 1, 1e-16)]),
    ]
    mixed = -rng.random(n)
    for _ in range(rng.integers(1, n // 2 + 2)):
        mixed[rng.integers(0, n)] = 0.0 if rng.random() < 0.5 else -0.0
    found.append(mixed)
    found.append(np.where(rng.random(n) < 0.5, 0.0, -0.0))
    poisoned = rng.standard_normal(n)
    poisoned[rng.integers(0, n)] = _nan(
        0x7FF8000000000123 if rng.random() < 0.5 else 0xFFF8000000000456
    )
    poisoned[rng.integers(0, n)] = 0.0
    found.append(poisoned)
    return found


def _payloads(rng: np.random.Generator, n: int) -> np.ndarray:
    """A waveform of `n` values with two to four NaNs of `PAYLOADS`, which
    the sum's adds meet in its order."""
    found = rng.standard_normal(n)
    for at in rng.choice(n, size=min(int(rng.integers(2, 5)), n), replace=False):
        found[at] = _nan(PAYLOADS[int(rng.integers(0, len(PAYLOADS)))])
    return found


class NumpyTest(unittest.TestCase):
    def test_the_pinned_numpy(self) -> None:
        """NumPy is the version whose orders the crate reproduces, with the
        buffer that it reduces in blocks of: another fails here first."""
        self.assertEqual(np.__version__, PINNED)
        self.assertEqual(np.getbufsize(), 8192)

    @unittest.skipUnless(AVX512, "NumPy's max here isn't its AVX-512 kernel's")
    def test_the_max_kernel_is_avx512s(self) -> None:
        """This machine's NumPy reduces a maximum by the AVX-512 kernel that
        numpy.rs reproduces, as its sign of zeros tells: of eight lanes, a
        zero's sign from 9 elements on that a maximum in turn doesn't give
        (numpy_tests.rs's patterns)."""
        pattern = np.array([-0.0, -1.0, 0.0, -0.0, -1.0, -1.0, -0.0, 0.0, -0.0])
        self.assertEqual(
            _bits(float(np.max(pattern))), _bits(_numpy.max(pattern.tolist()) or 0.0)
        )

    def test_each_as_numpy_gives_it(self) -> None:
        """Of seeded waveforms of each length, the sum, the maximum and the
        argmax, and the element-wise maximum of two, each NumPy's bits."""
        rng = np.random.default_rng(16)
        checked = 0
        for n in LENGTHS:
            for values in _waveforms(rng, n):
                listed = values.tolist()
                with self.subTest(n=n, checked=checked):
                    self.assertEqual(
                        _bits(_numpy.sum(listed)), _bits(float(np.sum(values)))
                    )
                    found = _numpy.max(listed)
                    assert found is not None
                    if AVX512:
                        self.assertEqual(_bits(found), _bits(float(np.max(values))))
                    else:
                        self.assertEqual(
                            found == found, np.max(values) == np.max(values)
                        )
                    self.assertEqual(_numpy.argmax(listed), int(np.argmax(values)))
                checked += 1
            if n > 1:
                values = _payloads(rng, n)
                listed = values.tolist()
                with self.subTest(n=n, payloads=True):
                    if AVX2:
                        self.assertEqual(
                            _bits(_numpy.sum(listed)), _bits(float(np.sum(values)))
                        )
                    if AVX512:
                        found = _numpy.max(listed)
                        assert found is not None
                        self.assertEqual(_bits(found), _bits(float(np.max(values))))
                    self.assertEqual(_numpy.argmax(listed), int(np.argmax(values)))
        other = np.roll(rng.standard_normal(64), 1)
        other[::3] = -0.0
        for a, b in [(0.0, -0.0), (-0.0, 0.0), *zip([0.0] * 64, other.tolist())]:
            self.assertEqual(
                _bits(_numpy.maximum(a, b)),
                _bits(_maximum_of(a, b, float(np.maximum(a, b)))),
            )
        pairs = (0.0, -0.0, 1.0, 5e-324, math.inf, -math.inf, *map(_nan, PAYLOADS))
        for a, b in itertools.product(pairs, pairs):
            numpy = float(np.maximum(np.array([a]), np.array([b]))[0])
            self.assertEqual(
                _bits(_numpy.maximum(a, b)), _bits(_maximum_of(a, b, numpy))
            )
        for a in _waveforms(rng, 40)[-1].tolist():
            for b in (0.0, -0.0, _nan(0x7FF8000000000123), 1.0):
                numpy = float(np.maximum(np.array([a]), np.array([b]))[0])
                self.assertEqual(
                    _bits(_numpy.maximum(a, b)), _bits(_maximum_of(a, b, numpy))
                )
        self.assertGreater(checked, 700)
        self.assertIsNone(_numpy.max([]))
        self.assertIsNone(_numpy.argmax([]))

    def test_arithmetic_as_x86_gives_it(self) -> None:
        """Of zeros of either sign, infinities, the least subnormal and NaNs
        of each payload, quiet and signaling, in each order, the crate's
        sum, difference, product and quotient of two are x86's on every
        machine (`_x86_arithmetic`), which is NumPy's where the machine is
        x86: an invalid operation's NaN of the sign bit set, and a NaN
        operand's, the first, quieted; and its sum of opposite infinities is
        x86's NaN too."""
        pairs = (0.0, -0.0, 1.0, 5e-324, math.inf, -math.inf, *map(_nan, PAYLOADS))
        ops = (
            (_numpy.add, np.add),
            (_numpy.subtract, np.subtract),
            (_numpy.multiply, np.multiply),
            (_numpy.divide, np.divide),
        )
        with np.errstate(all="ignore"):
            for (crate, ufunc), a, b in itertools.product(ops, pairs, pairs):
                numpy = float(ufunc(np.array([a]), np.array([b]))[0])
                expected = _x86_arithmetic(a, b, numpy)
                self.assertEqual(_bits(crate(a, b)), _bits(expected), (ufunc, a, b))
                if X86:
                    self.assertEqual(_bits(numpy), _bits(expected), (ufunc, a, b))
            for n in (2, 9, 130, 8193):
                values = np.ones(n)
                values[0], values[-1] = math.inf, -math.inf
                numpy = float(np.sum(values))
                expected = numpy if X86 else _nan(X86_INVALID)
                self.assertEqual(_bits(_numpy.sum(values.tolist())), _bits(expected), n)

    def test_x86_s_maximum_is_numpy_s(self) -> None:
        """`_x86_maximum`, which the test holds numpy.rs to off x86, is the
        machine's NumPy's element-wise maximum where the machine is x86, of
        zeros of either sign, infinities, the least subnormal and NaNs of
        each payload, in each order."""
        if not X86:
            self.skipTest("NumPy's maximum is its x86 loops' on x86 alone")
        pairs = (0.0, -0.0, 1.0, 5e-324, math.inf, -math.inf, *map(_nan, PAYLOADS))
        for a, b in itertools.product(pairs, pairs):
            for numpy in (
                float(np.maximum(a, b)),
                float(np.maximum(np.array([a]), np.array([b]))[0]),
            ):
                self.assertEqual(_bits(_x86_maximum(a, b)), _bits(numpy), (a, b))

    def test_an_x86_machine_is_held_to_its_numpy(self) -> None:
        """On an x86-64 machine, `X86` holds, so that numpy.rs is held to the
        machine's NumPy there and `_x86_maximum` to it in turn: a guard that
        took x86 for another machine would hold both to `_x86_maximum`
        alone, and skip the test of it, passing on nothing (commit d3855b4ac's
        review)."""
        if platform.machine().lower() not in ("x86_64", "amd64"):
            self.skipTest("the machine isn't x86-64")
        self.assertTrue(X86)


if __name__ == "__main__":
    unittest.main()
