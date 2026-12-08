# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's copies of a PDK's models, which its simulations include.

A copy holds the PDK's model files, its ngspice setup and its libraries'
SPICE files, laid out as the PDK's root, with each section of every
library in a file of its own, which decks include, and every `.lib`
reference an `.include` of one (sections.py): `<pdk>_models`, which
simulations simulate with, and `<pdk>_mismatch_models`, `--mismatch`, for
Monte Carlo samples, in which the cells that vary take their mismatch from
each instance (mismatch_models.py), those of Ledare's estimates of a
mismatch that the models don't draw too, each `--estimate`, its compiled
binary (estimates.proto). Both write Ledare's estimate of each finger's
stress, where the models leave it out, into the subcircuits that the
descriptor names (`Simulation.stress_subcircuits`), its coefficients from
`--stress`, the part of the estimate that holds them (stress_models.py),
before the mismatch is dealt. A file without any of them is copied as it
is.

It reads each file's cards as ngspice's own reader reads them in the
descriptor's compatibility (model_cards.py), with the PDK's own files that it
includes, never one that the copy rewrites, so that the copy doesn't depend on
the files' order, and reads again what it edited, to split it; it writes the
copy's texts once every file is read. Every file is split, which refuses a
library directive that Ledare doesn't know (`.libsave`). It fails to build if
ngspice can't read a file or the reader refuses one (model_cards.py), if a
library can't be split (sections.py), if a
reference names a section that its library doesn't define, if two of
its files would be one, a section's and a file of the PDK's or two
sections' (section `a.b` of `lib.spice` and section `b` of
`lib.spice.a`), or if a section or an include that the descriptor names,
of every corner or of a MOSFET corner or of a passive corner with it,
isn't in the copy, if the subcircuits aren't as the descriptor states
them (stress_models.py), if a card sets an option but those that it
knows to change nothing of what ngspice stores of a transient stored from a
later time, or measures a simulation (ledare/toolbox/ngspice/compile/stored.rs),
or if a `.subckt` card defines a subcircuit whose name begins with
`ledare_cards__` (ignoring case), which the deck compiler reserves for cloned
modules of cards under Monte Carlo (ledare/toolbox/ngspice/compile/netlister.rs).

    models --descriptor=<pdk>.binpb --simulation=<pdk>_simulation.binpb
        --root=<PDK_ROOT's directory> --variant=<pdk> --output=<directory>
        [--stress=<pdk>_<name>_coefficients.binpb]
        [--mismatch [--estimate=<pdk>_<name>.binpb ...]]
"""

from __future__ import annotations

import argparse
import os
import posixpath
import re
import shutil
import sys
from collections.abc import Collection, Sequence
from pathlib import Path

from ledare.pdk import estimate_part_pb2, pdk_pb2, section_files
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards, sections
from ledare.toolbox.ngspice.models.mismatch_models import Dealing
from ledare.toolbox.ngspice.models.stress_models import Stressing
from ledare.toolbox.spice import card_format_pb2


class ModelsError(ValueError):
    """A PDK's models that Ledare can't copy as its simulations need."""


def model_files(root: Path, variant: str) -> list[Path]:
    """The model files of `variant` under `root`: its ngspice setup and its
    libraries' SPICE files, as the PDK's `<variant>_simulation` has them."""
    return sorted(
        path
        for pattern in (
            f"{variant}/libs.tech/ngspice/**/*",
            f"{variant}/libs.ref/*/spice/**/*",
        )
        for path in root.glob(pattern)
        if path.is_file()
    )


# The options that a PDK's model files may set, each by a card `.option` or
# `.options` of assignments `<name>=<number>`, apart by blanks, a number of
# ASCII digits and a point, then an exponent or a SPICE scale's suffix, as
# ngspice reads it whole (it ignores a suffix after an exponent): `scale`, the pinned PDKs' one, `wnflag`, BSIM4's binning
# by a finger's width, which some versions of SKY130 set
# (model_bins_extraction.py), and `tnom`, the models' reference temperature,
# each of which changes neither a transient's steps nor what ngspice stores
# of one stored from a later time (ledare/toolbox/ngspice/compile/stored.rs). Others can,
# as `interp`, `nostepsizelimit` and `autostop` do, which the deck compiler,
# which reads a session's startup lines alone, couldn't tell; and ngspice
# reads a name through escapes (`nostep\sizelimit`), and another option
# after a value's operator (`scale=1u>nostepsizelimit`). Add one where it
# changes neither.
_OPTIONS = frozenset({"scale", "tnom", "wnflag"})
_NUMBER = r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:e[+-]?[0-9]+|meg|mil|[tgkmunpfa])?"
_ASSIGNMENT = rf"([a-z_][a-z0-9_]*)[ \t]*=[ \t]*{_NUMBER}"
_OPTION_WORDS = re.compile(rf"[ \t]*{_ASSIGNMENT}(?:[ \t]+{_ASSIGNMENT})*[ \t]*")
_OPTION_NAME = re.compile(_ASSIGNMENT)


def _refuse_options(reading: model_cards.Reading, name: str) -> None:
    """Refuses a card of `reading`, of the file `name`, that sets an option
    but those of `_OPTIONS`, or in another form, or that measures a
    simulation (`.meas`), which reads what ngspice stores of a transient."""
    for card in reading.cards:
        command = card.command
        if command.startswith(".meas"):
            raise ModelsError(
                f"{name}: {card.text.strip()} measures a simulation, which "
                "Ledare's model copies don't"
            )
        if not command.startswith(".opt"):
            continue
        words = card.text.strip()[len(command) :]
        if command not in (".option", ".options") or not _OPTION_WORDS.fullmatch(words):
            raise ModelsError(
                f"{name}: {card.text.strip()} isn't a card of options that Ledare reads"
            )
        for found in _OPTION_NAME.findall(words):
            if found not in _OPTIONS:
                raise ModelsError(
                    f"{name}: {card.text.strip()} sets {found}, which may change "
                    "what ngspice stores of a transient; Ledare's model copies "
                    f"take {', '.join(sorted(_OPTIONS))}"
                )


# Subcircuit prefix reserved by the deck compiler for cloned multi-placed
# `Body::Cards` modules under Monte Carlo
# (ledare/toolbox/ngspice/compile/netlister.rs, `per_instance`). Enforced here
# so no PDK model file can define a subcircuit that collides with a generated
# Cards clone without giving `LedareCompile` access to the model files.
_RESERVED_SUBCIRCUIT_PREFIX = "ledare_cards__"


def _refuse_reserved_subcircuits(
    cards: Sequence[model_cards.Card], copied: Collection[Path]
) -> None:
    """Refuses any `.subckt` card in `cards` whose name starts with
    `_RESERVED_SUBCIRCUIT_PREFIX` (ignoring ASCII case), and any `.lib...` card
    in an included file outside `copied` (which `sections.split` did not
    validate or expand)."""
    for card in cards:
        if card.command.startswith(".lib") and card.file not in copied:
            raise ModelsError(
                f"{card.file}: {card.text.strip()} is a library directive in an "
                "included file outside the copied models, which Ledare's model "
                "copies don't allow"
            )
        if card.command != ".subckt":
            continue
        words = card.text.split()
        if len(words) > 1 and words[1].lower().startswith(_RESERVED_SUBCIRCUIT_PREFIX):
            raise ModelsError(
                f"{card.file}: subcircuit {words[1]} uses the reserved prefix "
                f"{_RESERVED_SUBCIRCUIT_PREFIX!r}, which Ledare reserves for "
                "cloned modules of cards"
            )


def copy(
    root: Path,
    variant: str,
    output: Path,
    dealing: Dealing | None = None,
    named: Sequence[tuple[str, str]] = (),
    includes: Sequence[str] = (),
    stressing: Stressing | None = None,
    behaviour: str | None = None,
) -> None:
    """Copies the PDK's root marker and the model files of `variant` under
    `root` to `output`, each library's sections also in files of their
    own, with `stressing` the estimate of the stress written into its
    subcircuits and then with `dealing` the cells' mismatch dealt, each
    reading a file as ngspice reads it in the compatibility `behaviour`
    (model_cards.py), its includes the PDK's own files; and checks that each
    section that `named`
    names, as (its library, relative to `root`, the section), and each
    file of `includes` is in the copy."""
    output.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(root / "PDK_ROOT", output / "PDK_ROOT")
    # Each library's sections, and each reference, as (the file that
    # makes it, the library and the section), by paths relative to `root`.
    defined: dict[str, set[str]] = {}
    references: list[tuple[str, str, str]] = []
    # What each file of the copy is, by its path, so that no two are one.
    written: dict[str, str] = {}

    def claim(name: str, what: str) -> None:
        if name in written:
            raise ModelsError(f"{what} would be {name}, which is {written[name]}")
        written[name] = what

    def write(target: Path, text: str) -> None:
        target.write_bytes(text.encode("utf-8", errors="surrogateescape"))

    names = [path.relative_to(root).as_posix() for path in model_files(root, variant)]
    # Every file first, as the PDK has it, so that each reading below follows
    # a file's includes into the PDK's own files, as ngspice reads the PDK,
    # and never into one that the copy has rewritten, whatever the files'
    # order: a file's edits are in its place only while its own text is read
    # again, and what the copy writes is written once every file is read.
    for name in names:
        claim(name, "a file of the PDK's")
        target = output / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root / name, target)
    # What the copy writes in place of the PDK's text, by each file's path.
    rewritten: dict[str, str] = {}
    for name in names:
        target = output / name
        reading = model_cards.read_file(target, behaviour)
        _refuse_options(reading, name)
        text = original = reading.text
        # A file whose cards hold no library directive is read once: an edit
        # writes none, so that its split is None before and after it.
        directives = any(
            card.command.startswith((".lib", ".endl")) for card in reading.cards
        )
        stressed = stressing.stressed(name, reading) if stressing is not None else None
        if stressed is not None:
            text = stressed
            write(target, text)
            reading = model_cards.read_file(target, behaviour)
        dealt = dealing.deal(reading) if dealing is not None else None
        if dealt is not None:
            text = dealt
            write(target, text)
            if directives:
                reading = model_cards.read_file(target, behaviour)
        # Every file, which refuses a library directive that it doesn't know,
        # as `.libsave`.
        split = sections.split(reading, name)
        if text != original:
            shutil.copyfile(root / name, target)
        if split is None:
            if text != original:
                rewritten[name] = text
            continue
        rewritten[name] = split.text
        directory = posixpath.dirname(name)
        references += [
            (name, posixpath.normpath(posixpath.join(directory, file)), section)
            for file, section in split.references
        ]
        defined[name] = set(split.sections)
        for section, body in split.sections.items():
            own = section_files.section_file(name, section)
            claim(own, f"section {section} of {name}")
            rewritten[own] = body
    for name, text in rewritten.items():
        write(output / name, text)
    if stressing is not None:
        stressing.check()
    if dealing is not None:
        dealing.check()
    for name, library, section in references:
        if section.lower() not in defined.get(library, ()):
            raise ModelsError(
                f"{name} refers to section {section} of {library}, which no library "
                "of the models defines"
            )
    for library, section in named:
        if section.lower() not in defined.get(posixpath.normpath(library), ()):
            raise ModelsError(
                f"the descriptor names section {section} of {library}, which no "
                "library of the models defines"
            )
    for include in includes:
        if not (output / include).is_file():
            raise ModelsError(
                f"the descriptor includes {include}, which isn't a model file"
            )
    if names:
        # Read every copied model file with `own=False` after section splits and
        # reference checks so `.subckt` definitions reached through relative or
        # absolute `.include` directives (even outside `model_files()`) are
        # checked too, and any unvalidated `.lib` directive in an external
        # included helper is refused.
        copied = {
            Path(os.path.normpath(str((output / name).absolute()))) for name in written
        }
        _refuse_reserved_subcircuits(
            model_cards.read(
                [output / name for name in names],
                behaviour,
                kinds=(".subckt", ".lib"),
                own=False,
            ),
            copied,
        )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--descriptor", required=True)
    # The simulator's configuration (ledare/toolbox/ngspice/simulation.proto), which
    # names the libraries' sections and includes that the copy holds.
    parser.add_argument("--simulation", required=True)
    # The PDK's cards' facts (ledare/toolbox/spice/card_format.proto), whose
    # unit of length the copy's mismatch and stress are written in.
    parser.add_argument("--spice-card-format", required=True)
    parser.add_argument("--root", required=True)
    parser.add_argument("--variant", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--mismatch", action="store_true")
    # Ledare's estimates of a mismatch that the models don't draw, whose
    # form the copy for Monte Carlo samples takes, each its binary.
    parser.add_argument("--estimate", action="append", default=[])
    # Ledare's estimates of a finger's stress that the models leave out,
    # the part of each that holds its coefficients, which both copies write
    # into the subcircuits that the descriptor names.
    parser.add_argument("--stress", action="append", default=[])
    args = parser.parse_args(argv)
    if args.estimate and not args.mismatch:
        parser.error("--estimate goes with --mismatch")
    descriptor = pdk_pb2.Pdk.FromString(Path(args.descriptor).read_bytes())
    estimated = [
        estimate_part_pb2.EstimatePart.FromString(Path(path).read_bytes())
        for path in args.estimate
    ]
    stressed = [
        estimate_part_pb2.EstimatePart.FromString(Path(path).read_bytes())
        for path in args.stress
    ]
    simulation = simulation_pb2.Simulation.FromString(
        Path(args.simulation).read_bytes()
    )
    unit = card_format_pb2.CardFormat.FromString(
        Path(args.spice_card_format).read_bytes()
    ).length_unit_m
    named = [
        (library.file, library.section)
        for library in [
            *simulation.always,
            *simulation.diodes,
            *(library for corner in simulation.corners for library in corner.libs),
            *(
                library
                for corner in simulation.corners
                for passives in corner.passive_corners
                for library in passives.libs
            ),
        ]
    ]
    copy(
        Path(args.root),
        args.variant,
        Path(args.output),
        Dealing.of(descriptor, simulation, estimated, length_unit_m=unit)
        if args.mismatch
        else None,
        named,
        list(simulation.includes),
        Stressing.of(descriptor, simulation, stressed, unit),
        model_cards.ngbehavior(simulation.spiceinit),
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
