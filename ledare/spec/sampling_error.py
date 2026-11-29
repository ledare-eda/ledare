# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a test holds a statistic of Monte Carlo samples to: what it
expects, within the two-sided interval that their number gives the
statistic at `CONFIDENCE` (decisions/specs.md, "A test holds a statistic
of Monte Carlo samples to what it expects within the interval that their
number gives").

Samples are reproducible, so a test's statistic is the same in every run,
but a change that redeals them moves it by its sampling error; a
tolerance tighter than that error fails the redeal as it would a mistake,
and a looser one passes mistakes. The intervals are exact for normal
samples, as mismatch is to first order.
"""

from __future__ import annotations

import math
from collections.abc import Sequence

import numpy as np
from scipy import special

from ledare.spec.spec import Estimate

# How often what a test expects lies within the interval of a correct
# redeal of its samples.
CONFIDENCE = 0.999

# The probability on each side of the interval.
_TAIL = (1 - CONFIDENCE) / 2


def assert_mean(values: Sequence[float], expected: float, *, msg: str = "") -> None:
    """Fails unless the mean of the population that `values` sample may be
    `expected`: within Student's t s / sqrt(n) of theirs, of n - 1
    degrees of freedom."""
    array = np.asarray(values, dtype=np.float64)
    n = array.size
    if n < 2:
        raise ValueError(f"a mean's interval needs at least two values, got {n}")
    mean = float(np.mean(array))
    half = (
        float(special.stdtrit(n - 1, 1 - _TAIL))
        * float(np.std(array, ddof=1))
        / math.sqrt(n)
    )
    if not mean - half <= expected <= mean + half:
        raise AssertionError(
            _prefixed(
                msg,
                f"the mean of {n} samples, {mean:.4g}, puts the population's "
                f"between {mean - half:.4g} and {mean + half:.4g} at "
                f"{CONFIDENCE:.1%}, which excludes {expected:.4g}",
            )
        )


def assert_sigma(
    spread: Estimate, expected: float, *, of: int | None = None, msg: str = ""
) -> None:
    """Fails unless the standard deviation of the population that
    `spread`'s samples sample may be `expected`; `spread` is `spec.sigma`
    of them, or a multiple of it. Without `of`, `expected` is the
    population's own, and the interval the chi-square distribution's of
    n - 1 degrees of freedom. With it, `expected` is another estimate of
    it, of `of` samples independent of these, and the interval of the
    populations' ratio the F distribution's of n - 1 and `of` - 1."""
    n, estimate = spread.samples, abs(spread.estimate)
    if of is not None and (of < 2 or expected <= 0):
        raise ValueError(
            f"another estimate needs at least two samples and a spread, got "
            f"{expected} of {of}"
        )
    if of is None:
        # chdtri(k, p) is the chi-square value that k degrees exceed with
        # probability p.
        low = estimate * math.sqrt((n - 1) / float(special.chdtri(n - 1, _TAIL)))
        high = estimate * math.sqrt((n - 1) / float(special.chdtri(n - 1, 1 - _TAIL)))
        if not low <= expected <= high:
            raise AssertionError(
                _prefixed(
                    msg,
                    f"the standard deviation of {n} samples, {estimate:.4g}, "
                    f"puts the population's between {low:.4g} and {high:.4g} "
                    f"at {CONFIDENCE:.1%}, which excludes {expected:.4g}",
                )
            )
        return
    # The square of the estimates' ratio, over the populations', follows the
    # F distribution of n - 1 and of - 1 degrees, whose quantile at p is
    # fdtri(n - 1, of - 1, p).
    ratio = estimate / expected
    low = ratio / math.sqrt(float(special.fdtri(n - 1, of - 1, 1 - _TAIL)))
    high = ratio / math.sqrt(float(special.fdtri(n - 1, of - 1, _TAIL)))
    if not low <= 1 <= high:
        raise AssertionError(
            _prefixed(
                msg,
                f"the standard deviations of {n} samples, {estimate:.4g}, and "
                f"of {of}, {expected:.4g}, put their populations' ratio "
                f"between {low:.4g} and {high:.4g} at {CONFIDENCE:.1%}, "
                "which excludes 1",
            )
        )


def _prefixed(msg: str, text: str) -> str:
    return f"{msg}: {text}" if msg else text
