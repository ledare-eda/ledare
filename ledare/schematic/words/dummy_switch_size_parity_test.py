"""The parity of `dummy_switch_size`: what the crate `schematic_words`
computes in Rust (dummy_switch_size_answers.rs), which a script's
`dummy_switch_size(size, ratio)` and a drawn schematic's are, held to what
Python's computes (ledare/schematic/intents.py), which the routing
pictures' cases and docs/intents.md use, as the circuit parity test holds
the Rust finish to the Python (ledare/circuit/parity;
proposals/done/schematic_format.md, "The words, shared").

Each case of the corpus is a switch's size and a ratio, written, an int or
a pair of ints as a script writes one, which Python takes as
`Fraction(numerator, denominator)`, or read from a `ledare.Ratio` of the
parameters, which Python reads with `units.fraction`. Both answer the
dummy's size or a refusal, and the test holds them equal, results and
refusals' words, and holds the corpus to reach each refusal and both
shapes of a dummy: fewer fingers of the switch's width, and as many
narrower ones. A written ratio whose denominator is 0 is in no case: the
Rust refuses it when it reads it (`Ratio::new`), where Python's `Fraction`
raises ZeroDivisionError. Nor is a size that the declarations can't hold,
which the Rust refuses and Python's protobuf does in other words.

    dummy_switch_size_parity_test \\
        --answers=<dummy_switch_size_answers's path in the runfiles>
"""

from __future__ import annotations

import argparse
import itertools
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from fractions import Fraction
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2, units, units_pb2
from ledare.schematic.intents import dummy_switch_size
from ledare.schematic.words import dummy_switch_size_parity_pb2 as parity_pb2

# The switches' widths in nm: the double tail's and the StrongARM's, ones
# that their fingers divide and don't, one too wide for 32 bits, and none
# and less.
WIDTHS = (8000, 28000, 700, 2000, 1000, 3000, 1001, 999, 1, 0, -1000, 5_000_000_000)
FINGERS = (1, 2, 3, 4, 8, 0, -2)
# Each multiplier with its length.
MULTIPLIERS_AND_LENGTHS = ((1, 280), (3, 500))
# Each ratio, written and read: positive, reduced and not, at a sign each,
# and not positive.
RATIOS = (
    (1, 2),
    (3, 8),
    (2, 1),
    (1, 1),
    (1, 3),
    (2, 3),
    (5, 4),
    (7, 1),
    (2, 4),
    (-2, -4),
    (1, 1000),
    (0, 1),
    (-1, 2),
    (1, -2),
    (0, -5),
    (3, -4),
)
# Read alone: a written one whose denominator is 0 is no ratio.
READ_RATIOS = ((1, 0), (0, 0))

# Switches of one finger, each a width and a ratio, written and read,
# whose fingers would be no whole number of nm wide, so that the refusal
# writes the width of a finger as Python's `float` and `:g` do: at the
# boundaries of `:g`'s rounding, and with terms past 64 bits, which a
# float of each term would round twice.
ROUNDINGS = (
    # The review's: 999999 * 461171368857116863 / 4611686018427387921 nm,
    # a hair under 100000.5, which is "100000", where the terms' floats
    # divided give "100001".
    (999_999, (461_171_368_857_116_863, 4_611_686_018_427_387_921)),
    # The sixth significant digit rounds up, to the next power of ten.
    (1_999_999, (1, 2)),
    # A tie of the sixth digit, exact in binary: to the even, down and up.
    (246_913, (1, 2)),
    (246_915, (1, 2)),
    # Just below and just above a power of ten, inexact in binary.
    (1_999_999, (1, 200)),
    (2_000_001, (1, 200)),
    (99_999_999, (1, 10_000)),
    # Below 1e-4 and from 1e6, in an exponent's form.
    (1, (1, 100_000)),
    (3, (1, 70_000)),
    (2_000_001, (1, 2)),
    # Terms near and past 64 bits.
    (9_223_372_036_854_775_807, (1, 3)),
    (9_223_372_036_854_775_807, (2, 3)),
    (1_000_001, (9_223_372_036_854_775_807, 9_223_372_036_854_775_806)),
    (999_999, (4_611_686_018_427_387_903, 4_611_686_018_427_387_904)),
    (999_999, (1, 9_223_372_036_854_775_807)),
    (9_223_372_036_854_775_807, (9_223_372_036_854_775_805, 9_223_372_036_854_775_806)),
    (7, (3_074_457_345_618_258_602, 9_223_372_036_854_775_807)),
)

# The words of each of Python's refusals, which the corpus reaches.
REFUSALS = (
    "a dummy switch's ratio is positive, not ",
    "the switch's fingers are positive, not ",
    "no whole number of nanometres",
    "a ratio's denominator is positive, got ",
)


def corpus() -> list[parity_pb2.Case]:
    """Every case: each size with each ratio, written and read."""
    ratios = [(ratio, written) for ratio in RATIOS for written in (True, False)]
    ratios += [(ratio, False) for ratio in READ_RATIOS]
    cases = []
    for width, fingers, (multiplier, length), (
        (numerator, denominator),
        written,
    ) in itertools.product(WIDTHS, FINGERS, MULTIPLIERS_AND_LENGTHS, ratios):
        size = parity_pb2.Size(
            width_nm=width, length_nm=length, fingers=fingers, multiplier=multiplier
        )
        cases.append(
            parity_pb2.Case(
                switch_size=size,
                numerator=numerator,
                denominator=denominator,
                written=written,
            )
        )
    return cases + roundings()


def roundings() -> list[parity_pb2.Case]:
    """The cases of `ROUNDINGS`, each written and read."""
    return [
        parity_pb2.Case(
            switch_size=parity_pb2.Size(
                width_nm=width, length_nm=280, fingers=1, multiplier=1
            ),
            numerator=numerator,
            denominator=denominator,
            written=written,
        )
        for width, (numerator, denominator) in ROUNDINGS
        for written in (True, False)
    ]


def python_answer(case: parity_pb2.Case) -> parity_pb2.Answer:
    """What Python's `dummy_switch_size` answers of `case`."""
    given = case.switch_size
    switch = parameters_pb2.MosfetSize(
        w=units.nm(given.width_nm),
        l=units.nm(given.length_nm),
        fingers=given.fingers,
        multiplier=given.multiplier,
    )
    try:
        if case.written:
            ratio = Fraction(case.numerator, case.denominator)
        else:
            ratio = units.fraction(
                units_pb2.Ratio(numerator=case.numerator, denominator=case.denominator)
            )
        size = dummy_switch_size(switch, ratio)
    except ValueError as refused:
        return parity_pb2.Answer(refused=str(refused))
    return parity_pb2.Answer(
        size=parity_pb2.Size(
            width_nm=units.length_nm(size.w),
            length_nm=units.length_nm(size.l),
            fingers=size.fingers,
            multiplier=size.multiplier,
        )
    )


def rust_answers(
    program: Path, cases: list[parity_pb2.Case]
) -> list[parity_pb2.Answer]:
    """What `dummy_switch_size_answers` answers of `cases`, in their order."""
    with tempfile.TemporaryDirectory() as directory:
        written = Path(directory) / "cases.binpb"
        written.write_bytes(parity_pb2.Cases(cases=cases).SerializeToString())
        output = Path(directory) / "answers.binpb"
        command = [str(program), f"--cases={written}", f"--output={output}"]
        run = subprocess.run(command, capture_output=True, text=True, check=False)
        if run.returncode != 0:
            raise RuntimeError(
                f"dummy_switch_size_answers exited {run.returncode}: {run.stderr.strip()}"
            )
        answers = parity_pb2.Answers.FromString(output.read_bytes())
    return list(answers.answers)


def described(case: parity_pb2.Case) -> str:
    size = case.switch_size
    ratio = "written" if case.written else "read"
    return (
        f"w={size.width_nm} l={size.length_nm} fingers={size.fingers} "
        f"multiplier={size.multiplier}, ratio {case.numerator}/{case.denominator} "
        f"{ratio}"
    )


def differences(
    cases: Sequence[parity_pb2.Case],
    python: Sequence[parity_pb2.Answer],
    rust: Sequence[parity_pb2.Answer],
) -> list[str]:
    """Each case whose answers differ, with both."""
    if len(rust) != len(cases):
        return [f"{len(cases)} cases, and the Rust answers {len(rust)}"]
    return [
        f"{described(case)}:\n  Python: {theirs}  Rust: {ours}"
        for case, theirs, ours in zip(cases, python, rust)
        if theirs != ours
    ]


def unreached(
    cases: Sequence[parity_pb2.Case], python: Sequence[parity_pb2.Answer]
) -> list[str]:
    """What the corpus should reach of Python's and doesn't: each refusal,
    a dummy of fewer fingers and one of as many, and each case of
    `ROUNDINGS` refused with the width of a finger."""
    refused = [answer.refused for answer in python if answer.HasField("refused")]
    missing = [
        f"no case is refused with {words!r}"
        for words in REFUSALS
        if not any(words in refusal for refusal in refused)
    ]
    by_case = dict(zip((case.SerializeToString() for case in cases), python))
    missing += [
        f"{described(case)} is no refusal of a finger's width: {by_case[key]}"
        for case in roundings()
        if "no whole number of nanometres"
        not in by_case[key := case.SerializeToString()].refused
    ]
    shapes = {
        answer.size.fingers < case.switch_size.fingers
        for case, answer in zip(cases, python)
        if answer.HasField("size")
    }
    if shapes != {True, False}:
        missing.append(f"the dummies of fewer fingers and of as many are {shapes}")
    return missing


def located(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(found)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--answers", required=True)
    args = parser.parse_args(argv)
    cases = corpus()
    python = [python_answer(case) for case in cases]
    rust = rust_answers(located(args.answers), cases)
    problems = differences(cases, python, rust) + unreached(cases, python)
    for problem in problems:
        print(problem)
    if problems:
        print(f"{len(problems)} problems in {len(cases)} cases")
        return 1
    print(f"{len(cases)} cases answered alike")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
