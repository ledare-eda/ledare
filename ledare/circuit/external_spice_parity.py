# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The parity of external SPICE's grammar in Rust, the crate
`external_spice` (external_spice.rs), with external_spice.py's
(proposals/done/layout_in_rust.md, step 11b): a text and mutations of it
(`mutations`), each parsed by both, with and without the names that Magic
makes up, and the values that it holds read by both, and the descriptor's
vocabulary, compared as messages (external_spice_probe.proto), the Rust's
by its probe program run as a process, found in the runfiles
(`differences`).

As a program, of an extracted netlist, which the parity aspect runs on
every block's (external_spice_parity.bzl), the file itself read by each
language as its callers read one, and its text and the mutations of it as
the Python read it:

    external_spice_parity --extracted=<path> --pdk-manifest=<path> --out=<path>

It writes how many cases and values were the same, or prints the first
differences and exits 1."""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.circuit import external_spice, external_spice_probe_pb2
from ledare.pdk import pdk as pdk_lib

# The probe program, in the runfiles, as its target builds it.
PROGRAM = ledare_runfiles.own_path("ledare/circuit/external_spice_probe")

# Values that every probe reads beside a text's own: of the grammar, with
# each suffix, and beside it (including non-ASCII digits, which both refuse).
NUMBERS = (
    "1",
    "5",
    "1.5",
    "2.5e+3p",
    "8u",
    "1f",
    "93.59999f",
    "2n",
    "3m",
    "1e-07",
    "٥",
    "١.٥e-٣",
    "1" * 21,
    "1" * 22,
    "1.",
    "1e5",
    "1e+123",
    "-1",
    "1k",
    "1meg",
    "0e09f",
    "",
    "x",
)

# How many of a text's cards are mutated, spread over it.
CARDS_MUTATED = 6


def _node_variants(first: str, instance: str | None) -> list[str]:
    """Nodes to put in place of a card's first node, `first`: of the
    grammar's refusals, Magic's made-up name, `first` in another case, and
    one named inside an X card, `instance`."""
    variants = ["gnd", "GND", "0", "Temper", "n#", "1a", "a..b", "_x.y", "a.", "é"]
    variants.append(first.upper() if first.upper() != first else first.lower())
    if instance is not None:
        variants.append(f"{instance.lower()}.d")
    return variants


def _card_variants(line: str, instance: str | None) -> list[str]:
    """Mutations of the card `line`."""
    words = line.split(" ")
    kind = words[0][:1]
    found = [
        line.replace(" ", "  ", 1),
        line + " ",
        " " + line,
        words[0].lower() + line[len(words[0]) :],
        "Q" + line[1:],
        line + " ; note",
        line + ";x",
        line + " ;",
        " ".join([*words[:-2], words[-1], words[-2]]) if len(words) > 2 else line,
        " ".join(words[:-1]),
        " ".join([words[0], *words[2:]]),
    ]
    if len(words) > 1:
        for node in _node_variants(words[1], instance):
            found.append(" ".join([words[0], node, *words[2:]]))
    parameters = [k for k, word in enumerate(words) if "=" in word]
    if kind in ("X", "D"):
        found += [
            line + " ledare_stress_on=1",
            line + " zz=1",
            line + " =1",
            line + " a=b=c",
        ]
        if parameters:
            first = parameters[0]
            name = words[first].partition("=")[0]
            found.append(line + " " + words[first])
            found.append(line + " " + name.upper() + "=1")
            for value in (
                "1k",
                "1e309",
                "1.5f",
                "1.5u",
                "0.5p",
                "2n",
                "3m",
                "1.e5",
                "1" * 22,
                "5e+1",
            ):
                changed = [*words]
                changed[first] = f"{name}={value}"
                found.append(" ".join(changed))
    if kind in ("R", "C") and len(words) >= 4:
        for value in (
            "0.0001",
            "0.001",
            "1k",
            "1f",
            "1p",
            "1n",
            "1u",
            "1m",
            "1e-4",
            "1e-04",
        ):
            found.append(" ".join([*words[:3], value, *words[4:]]))
        found.append(line + " m=2")
    return found


def mutations(text: str) -> list[str]:
    """`text` and mutations of it: of the whole, and of some of its cards,
    each of them changed, doubled and doubled in another case. Each is
    parsed both with and without the names that Magic makes up (`probe`)."""
    lines = text.split("\n")
    found: list[str] = [text, ""]
    whole = [
        text.replace(".ends", "* .ends", 1),
        text + "R9 a b 1\n",
        text.replace("\n", "\r\n", 1),
        text.replace("\n", " \t\n", 1),
        text.replace(" ", "é", 1),
        "+ x\n" + text,
        text.replace("\n.ends", "\n.ends other", 1),
        text.replace("\n.ends", "\n.ends top extra", 1),
    ]
    subckt = next(
        (k for k, line in enumerate(lines) if line.startswith(".subckt")), None
    )
    if subckt is not None:
        words = lines[subckt].split(" ")

        def with_header(header: str, at: int = subckt) -> str:
            return "\n".join([*lines[:at], header, *lines[at + 1 :]])

        whole += [
            with_header(" ".join([*words, words[-1]])),
            with_header(" ".join([words[0], "gnd", *words[2:]])),
            with_header(" ".join([words[0], "1bad", *words[2:]])),
            with_header(" ".join([*words, words[2].upper()]))
            if len(words) > 2
            else text,
            with_header(lines[subckt] + "\n+ extra_pin"),
            with_header(lines[subckt] + "\n* between\n+ extra_pin"),
            with_header("* no subckt"),
        ]
    found += whole
    cards = [
        k
        for k, line in enumerate(lines)
        if line and not line.startswith("*") and line[0] in ("R", "C", "X", "D")
    ]
    instance = next((lines[k].split(" ")[0] for k in cards if lines[k][0] == "X"), None)
    step = max(1, len(cards) // CARDS_MUTATED)
    for k in cards[::step][:CARDS_MUTATED]:
        name = lines[k].split(" ")[0]
        rest = lines[k][len(name) :]
        variants = _card_variants(lines[k], instance)
        variants += [
            lines[k] + "\n" + lines[k],
            lines[k] + "\n" + name + "a" + rest,
            name + "a" + rest + "\n" + name + "A" + rest,
        ]
        for variant in variants:
            mutated = "\n".join([*lines[:k], variant, *lines[k + 1 :]])
            found.append(mutated)
    return found


def values(text: str) -> list[str]:
    """The values that `text`'s cards hold, each once, in order: its
    parameters' and its R and C cards' own."""
    found: dict[str, None] = {}
    for line in text.split("\n"):
        if not line or line.startswith("*"):
            continue
        words = line.split(" ")
        for word in words:
            if "=" in word:
                found[word.partition("=")[2]] = None
        if words[0][:1] in ("R", "C") and len(words) >= 4:
            found[words[3]] = None
    return list(found)


def probe(
    module: str, texts: Sequence[str], numbers: Sequence[str]
) -> external_spice_probe_pb2.SpiceProbe:
    """The probe of `texts`, each of module `module` and each parsed both
    without and with the names that Magic makes up, and of `numbers`."""
    return external_spice_probe_pb2.SpiceProbe(
        cases=[
            external_spice_probe_pb2.SpiceProbeCase(
                module=module, text=text, generated=generated
            )
            for text in texts
            for generated in (False, True)
        ],
        numbers=numbers,
    )


def _text(case: external_spice_probe_pb2.SpiceProbeCase) -> str:
    """The case's text, or its file's, as the Python's callers read an
    extracted netlist (`Path.read_text`)."""
    return Path(case.path).read_text() if case.path else case.text


def _cells(
    cells: Mapping[str, frozenset[str]],
) -> list[external_spice_probe_pb2.SpiceProbeCell]:
    return [
        external_spice_probe_pb2.SpiceProbeCell(
            cell=cell, parameters=sorted(cells[cell])
        )
        for cell in sorted(cells)
    ]


def python_readings(
    found: external_spice_probe_pb2.SpiceProbe, pdk: pdk_lib.Pdk | None
) -> external_spice_probe_pb2.SpiceProbeReadings:
    """What external_spice.py makes of `found`'s texts and values, and of
    the vocabulary of `pdk`, its descriptor and its simulator's
    configuration."""
    readings = external_spice_probe_pb2.SpiceProbeReadings()
    try:
        vocabulary = external_spice.vocabulary(pdk)
    except ValueError as error:
        readings.vocabulary.error = str(error)
        vocabulary = external_spice.Vocabulary({}, {})
    else:
        readings.vocabulary.subcircuits.extend(_cells(vocabulary.subcircuits))
        readings.vocabulary.models.extend(_cells(vocabulary.models))
    for case in found.cases:
        reading = readings.readings.add()
        try:
            spice = external_spice.parse(
                case.module, _text(case), vocabulary, generated=case.generated
            )
        except external_spice.SpiceError as error:
            reading.error = str(error)
            continue
        parsed = reading.parsed
        parsed.head.extend(spice.head)
        parsed.subckt = spice.subckt
        parsed.pins.extend(spice.pins)
        parsed.widths.extend(spice.widths)
        for item in spice.body:
            added = parsed.body.add()
            if isinstance(item, str):
                added.comment = item
                continue
            card = added.card
            card.words.extend(item.words)
            card.line = item.line
            card.comment = item.comment
            card.nodes.extend(item.nodes)
            card.cell = item.cell
            card.parameter_names.extend(item.parameters)
            card.parameter_values.extend(item.parameters.values())
            card.text = item.text()
        parsed.ends.extend(spice.ends)
        parsed.tail.extend(spice.tail)
        parsed.text = spice.text()
        parsed.lines.extend(spice.lines())
        parsed.comments = spice.comments
    for value in found.numbers:
        number = readings.numbers.add()
        try:
            number.value = external_spice.number(value)
        except external_spice.SpiceError as error:
            number.error = str(error)
    return readings


def rust_readings(
    found: external_spice_probe_pb2.SpiceProbe, pdk: pdk_lib.Pdk | None
) -> external_spice_probe_pb2.SpiceProbeReadings:
    """What the crate makes of them, by its probe program; a RuntimeError
    with what it wrote where it fails."""
    files = runfiles.Create()
    program = files.Rlocation(PROGRAM) if files is not None else None
    if program is None or not Path(program).exists():
        raise RuntimeError(f"{PROGRAM} is not in the runfiles")
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / "cases.binpb").write_bytes(found.SerializeToString())
        command = [program, f"--cases={root / 'cases.binpb'}", f"--out={root / 'out'}"]
        if pdk is not None:
            (root / "descriptor.binpb").write_bytes(pdk.descriptor.SerializeToString())
            command.append(f"--descriptor={root / 'descriptor.binpb'}")
            (root / "simulation.binpb").write_bytes(
                pdk_lib.simulation_of(pdk).SerializeToString()
            )
            command.append(f"--simulation={root / 'simulation.binpb'}")
        done = subprocess.run(command, capture_output=True, check=False)
        if done.returncode != 0:
            raise RuntimeError(
                f"{PROGRAM} failed: {done.stderr.decode(errors='replace')}"
            )
        written = (root / "out").read_bytes()
    return external_spice_probe_pb2.SpiceProbeReadings.FromString(written)


def differences(
    found: external_spice_probe_pb2.SpiceProbe, pdk: pdk_lib.Pdk | None
) -> list[str]:
    """Where the two differ, each a line naming the case or the value, at
    most ten."""
    python = python_readings(found, pdk)
    rust = rust_readings(found, pdk)
    unlike: list[str] = []
    if python.vocabulary != rust.vocabulary:
        unlike.append(f"the vocabulary: {python.vocabulary} against {rust.vocabulary}")
    if len(python.readings) != len(rust.readings) or len(python.numbers) != len(
        rust.numbers
    ):
        return [*unlike, "the readings' counts"]
    for case, a, b in zip(found.cases, python.readings, rust.readings, strict=True):
        if a != b:
            named = case.path or repr(case.text[:200])
            unlike.append(f"case {named} (generated {case.generated}): {a} against {b}")
    for value, a, b in zip(found.numbers, python.numbers, rust.numbers, strict=True):
        if a != b:
            unlike.append(f"value {value!r}: {a} against {b}")
    return unlike[:10]


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    for flag in ("extracted", "pdk-manifest", "out"):
        parser.add_argument("--" + flag, required=True)
    args = parser.parse_args(argv)
    path = Path(args.extracted)
    text = path.read_text()
    found = probe(path.stem, mutations(text), [*NUMBERS, *values(text)])
    # The file itself, read by each language as its callers read it, beside
    # its text as the Python read it and the mutations of that.
    for generated in (False, True):
        found.cases.add(
            module=path.stem, path=str(path.absolute()), generated=generated
        )
    unlike = differences(found, pdk_lib.from_manifest(Path(args.pdk_manifest)))
    if unlike:
        print(f"{path}: the crate differs from external_spice.py:", file=sys.stderr)
        for line in unlike:
            print("  " + line, file=sys.stderr)
        return 1
    files = sum(1 for case in found.cases if case.path)
    Path(args.out).write_text(
        f"{len(found.cases)} cases, {files} of them the file itself, and "
        f"{len(found.numbers)} values the same\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
