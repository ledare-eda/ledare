# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the quantiles that bound a statistic of Monte Carlo samples,
scipy's, which the crate `expectations` compiles in (quantiles.rs, of
quantiles.proto's `Quantiles`): of each number of degrees of freedom from 1
to `--degrees`, the chi-square values that they exceed with probability
1 - `--confidence` and with `--confidence`, and the value of Student's t
below which `--confidence` of it lies, as spec.py's `sigma` and `mean` took
them from scipy at each call before the crate held them, with the same
probabilities. A build action runs it, so that only it carries scipy, and no
program that bounds a statistic does (decisions/specs.md, "A statistic of
Monte Carlo samples is checked by its one-sided 95 % confidence bound,
...")."""

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from scipy import special

from ledare.spec import quantiles_pb2


def chi_square_exceeded(degrees: int, probability: float) -> float:
    """The chi-square value that `degrees` degrees of freedom exceed with
    `probability` (scipy's `chdtri`)."""
    return float(special.chdtri(degrees, probability))


def student_t(degrees: int, probability: float) -> float:
    """The value of Student's t distribution of `degrees` degrees of
    freedom below which `probability` of it lies (scipy's `stdtrit`)."""
    return float(special.stdtrit(degrees, probability))


def table(confidence: float, degrees: int) -> quantiles_pb2.Quantiles:
    """The quantiles at `confidence` of 1 to `degrees` degrees of freedom:
    of the chi-square, those exceeded with probability `tail`, 1 -
    `confidence`, and 1 - `tail`, as spec.py computed both."""
    tail = 1 - confidence
    found = quantiles_pb2.Quantiles(confidence=confidence)
    for of in range(1, degrees + 1):
        found.chi_square_high.append(chi_square_exceeded(of, tail))
        found.chi_square_low.append(chi_square_exceeded(of, 1 - tail))
        found.student_t.append(student_t(of, confidence))
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--confidence", type=float, required=True)
    parser.add_argument("--degrees", type=int, required=True)
    parser.add_argument("out", type=Path)
    args = parser.parse_args(argv)
    found = table(args.confidence, args.degrees)
    args.out.write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
