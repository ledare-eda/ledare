# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The runner's crate's check of what a session read back of what ngspice
simulated of Ledare's estimate of each finger's stress
(ledare/spec/runner/readback.rs, `checked`), through its extension,
`ledare.spec._readback`, which readback_test.py holds to what readback.py
gave before it went. A session simulated in process is held to its
read-backs by its solve program, which records them, and the runner's
reader, which refuses a session whose records hold a problem
(ledare/spec/measurements/framework/sessions.py)."""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass

from ledare.sim import readback, stress
from ledare.spec import _readback


@dataclass(frozen=True)
class Checked:
    """What a session's read-backs showed: how many BSIM4 instances they
    read, a sample's once, how many of them took a stress (sa and sb above
    0, nf 1), the scales that their delvto shows, and each problem, naming
    the instance and what ngspice had."""

    instances: int = 0
    fingers: int = 0
    scales: frozenset[float] = frozenset()
    problems: tuple[str, ...] = ()


def checked(
    outputs: Mapping[str, bytes],
    read_back: str,
    seeds: Sequence[int],
    negated: bool,
    scales: Collection[float],
    cells: Mapping[str, stress.Coefficients],
    *,
    mosfets: int | None = None,
    fingers: int | None = None,
) -> Checked:
    """The runner's crate's check of a session's result, its `outputs` by
    their names, which the source called `read_back` wrote: of each of
    `seeds`, and with `negated`, of a sample's circuit with every dealt
    value negated too, each instance held to the estimate at the scale of
    `scales`, those that its netlist carries, by `cells`' coefficients, and
    where given, ngspice's counts of its instances to `mosfets` and
    `fingers`. A readback.ReadbackError, in the crate's words, where the
    result has no read-back that reads or another source wrote it.

    It takes a session's limits, as the pools do, which differ from the
    Python check that the crate replaced (ledare/sim/readback.py, until
    step 8) only where no session reaches them:

    - a read-back is UTF-8 text, and its numbers are of ASCII digits, as
      ngspice's %.17g writes them: one of other bytes is refused, as one
      of other digits is no number, where the Python raised a
      UnicodeDecodeError, and read Unicode digits as Python's `float`
      does;
    - a finger of no width takes no shift, and passes where its delvto and
      mulu0 are 0 and 1, as the crate's division by its width gives an
      infinite ratio, where the Python raised a ZeroDivisionError;
    - `seeds`, `mosfets` and `fingers` are a session's uint32 fields: a
      negative one, or one beyond 4294967295, raises an OverflowError, as
      the extension converts it, where the Python named it in a problem or
      found no read-back of it."""
    try:
        instances, shifted, shown, problems = _readback.checked(
            dict(outputs),
            read_back,
            list(seeds),
            negated,
            list(scales),
            {
                cell: (c.kvth0, c.ku0, c.wkvth0, c.wku0, c.reference)
                for cell, c in cells.items()
            },
            mosfets,
            fingers,
        )
    except ValueError as error:
        raise readback.ReadbackError(str(error)) from None
    return Checked(instances, shifted, frozenset(shown), tuple(problems))


def raise_problems(found: Checked, session: str) -> None:
    """Raises a readback.ReadbackError of `found`'s problems, of `session`,
    in the runner's crate's words, if it has any."""
    error = _readback.problems(list(found.problems), session)
    if error is not None:
        raise readback.ReadbackError(error)


def seeds(names: Iterable[str]) -> list[int]:
    """The seeds whose analyses a result's outputs, by their `names`, hold,
    each `<seed>_<index>.raw`, each once, in increasing order: of ASCII
    digits, and within a session's uint32 seed, as the deck compiler names
    them. A name of a seed beyond it names none, as the pools take it (the
    runner's crate's `seeds`), where the Python check that the crate
    replaced gave it."""
    return _readback.seeds(list(names))
