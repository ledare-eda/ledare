"""Ledare's estimate of each finger's stress from the length of its
diffusion, written into its copies of a PDK's models, where the models
leave it out (`PdkEstimate.stress` in estimates.proto).

The descriptor names the section of the PDK's models that wraps each of its
MOSFET models in the subcircuit that the netlists call
(`Simulation.stress_subcircuits`), whose model's instance shifts its
threshold by `delvto` and its mobility by `mulu0` for its mismatch. In the
subcircuit of the cell of each of the descriptor's MOSFET classes and
polarities, the copy declares the instance parameter `stress.PARAMETER`,
the scale of the estimate's coefficients, which the netlister writes on
each extracted finger, refusing one without it (ic/ledare/sim/netlister.py,
`_stress`), and 0 by default for a schematic's instances, whose
`sa` and `sb` are 0, where the shift is none whatever the scale; assigns
the shift and the factor of the
estimate's coefficients of that class and polarity (`stress.lines`); and
adds the shift to `delvto` and multiplies the factor into `mulu0`.
GF180MCU's

    .subckt nfet_03v3 d g s b w=1e-5 ... sa=0 sb=0 sd=0
    ...
    m0 d g s b nfet_03v3 ad=ad as=as delvto='mis_vth*sw_stat_mismatch' ... mulu0='1-mis_k*sw_stat_mismatch' ...
    .ends nfet_03v3

becomes

    .subckt nfet_03v3 d g s b w=1e-5 ... sa=0 sb=0 sd=0 ledare_stress=0
    ...
    .param ledare_stress_on='((sa>0)&&(sb>0)&&(nf==1))?ledare_stress:0'
    ...
    m0 d g s b nfet_03v3 ad=ad as=as delvto='(mis_vth*sw_stat_mismatch)+ledare_stress_dvth0' ... mulu0='(1-mis_k*sw_stat_mismatch)*ledare_stress_mulu0' ...
    .ends nfet_03v3

in the library's text, before its sections are split into their files
(sections.py), so that the library and its section's file are the same,
and every corner's section that loads the section loads the estimate. The
copy for Monte Carlo samples deals the mismatch of the edited text
(mismatch_models.py), whose draws the edit leaves as they were.

So that a change of the PDK's models stops the build rather than
simulating the estimate otherwise, or not at all, these are errors: a
library that the descriptor names that isn't a model file, or that doesn't
define its section once; a section that doesn't define each class's cell's
subcircuit once, or a subcircuit without its `.ends`; a section that
includes a file or a library's section, whose cards ngspice inserts before
it joins continuations, so that they could continue a card that the copy
matched or define a class's subcircuit again (ic/ledare/sim/spice_cards.py),
or that ngspice may read otherwise as a whole; a subcircuit whose
.subckt line doesn't declare `w`, `l`, `sa`, `sb` and `nf`, which the
estimate reads, or already declares a name that the estimate's lines
assign; a .subckt card or a model's instance continued, as ngspice joins
a continuation line to the card before it across comments and blank
lines, or with an end-of-line comment; a subcircuit whose body doesn't
hold one
model's instance, the one line that begins with "m", or whose instance
doesn't pass the subcircuit's `w`, `l`, `sa`, `sb` and `nf` to its model,
or doesn't give `delvto` and `mulu0` once each, quoted, as the descriptor
states them; an estimate without the coefficients of each class and
polarity of the descriptor's, or with those of a class or polarity that it
doesn't have; and more than one estimate, as the subcircuits take one
scale. models.py writes the copies with `Stressing`.
"""

from __future__ import annotations

import posixpath
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.pdk import estimate_part_pb2, pdk_pb2
from ic.ledare.sim import spice_cards, stress

_LIB = re.compile(r"^\.lib\s+(\S+)\s*$", re.IGNORECASE)
_ENDL = re.compile(r"^\.endl\b\s*(\S*)", re.IGNORECASE)
# What the estimate's lines read of the subcircuit's parameters, which its
# model's instance must pass on as they are.
_READ = ("w", "l", "sa", "sb", "nf")


class StressModelsError(ValueError):
    """A PDK's models whose MOSFET subcircuits aren't as its descriptor
    states, which the copy can't write the estimate of the stress into."""


def _command(card: spice_cards.Card) -> str:
    """The first word of `card`, in lower case."""
    return card.text.split()[0].lower()


def _read(
    card: spice_cards.Card, lines: list[str], cell: str, what: str
) -> spice_cards.Element:
    """`card`, which the copy rewrites, `what` of `cell`'s subcircuit, read
    as ngspice reads it: one line, without an end-of-line comment."""
    if card.continued:
        raise StressModelsError(
            f"{cell}'s {what} is continued, across comments and blank lines as "
            f"ngspice joins it: {' / '.join(lines[i] for i in card.lines)}"
        )
    if card.commented:
        raise StressModelsError(
            f"{cell}'s subcircuit has a line with an end-of-line comment, whose "
            f"card isn't the line that the copy matches: {lines[card.lines[0]]}"
        )
    try:
        return spice_cards.element(card)
    except spice_cards.CardError as error:
        raise StressModelsError(
            f"{cell}'s {what} is a card that ngspice may read otherwise than the "
            f"copy: {error}"
        ) from None


def _subcircuit(
    found: list[spice_cards.Card],
    lines: list[str],
    cell: str,
    coefficients: stress.Coefficients,
    stated: pdk_pb2.StressSubcircuits,
    length_unit_m: float,
) -> dict[int, list[str]]:
    """The lines that replace each line, by its index in `lines`, of the
    subcircuit of `cell`, whose cards are `found`, from its .subckt card to
    the last before its .ends, as ngspice reads them, with the estimate of
    `coefficients` (see the module's docstring)."""
    header, *body = found
    instances = [card for card in body if card.text[0] in "mM" and not card.dropped]
    if len(instances) != 1:
        raise StressModelsError(
            f"{cell}'s subcircuit holds {len(instances)} models' instances, cards "
            "that begin with m, not one"
        )
    (instance,) = instances
    # ngspice joins a continuation line to the card before it across
    # comments and blank lines, of any of their forms (spice_cards.py), so
    # that one could extend the .subckt card or the model's instance's past
    # what the copy matched, as `+ mulu0=...` after a comment would give the
    # model another mulu0; and a card with an end-of-line comment isn't the
    # line that the copy rewrites. Other cards, as model cards, may be
    # continued.
    declared = _read(header, lines, cell, ".subckt line").parameters
    model = _read(instance, lines, cell, "model's instance")
    for card in body:
        try:
            spice_cards.words(card)
        except spice_cards.CardError as error:
            raise StressModelsError(
                f"{cell}'s subcircuit has a card that ngspice may read otherwise "
                f"than the copy: {error}"
            ) from None
    missing = [name for name in _READ if name not in declared]
    if missing:
        raise StressModelsError(
            f"{cell}'s .subckt line doesn't declare {', '.join(missing)}, which "
            f"the estimate of the stress reads: {lines[header.lines[0]]}"
        )
    taken = sorted(
        {
            name.lower()
            for card in found
            if not card.dropped
            for name in re.findall(rf"(?i)\b{stress.PARAMETER}\w*", card.text)
        }
    )
    if taken:
        raise StressModelsError(
            f"{cell}'s subcircuit already assigns or reads {', '.join(taken)}, "
            "a name of the estimate of the stress's"
        )
    unpassed = [
        name
        for name in _READ
        if name not in model.parameters or model.parameters[name].value.lower() != name
    ]
    shown = lines[instance.lines[0]]
    if unpassed:
        raise StressModelsError(
            f"{cell}'s model's instance doesn't pass the subcircuit's "
            f"{', '.join(unpassed)} on as they are: {shown}"
        )
    written = {word.start: word.text for word in model.words}
    for name, expected, joined in (
        ("delvto", stated.delvto, f"+{stress.THRESHOLD}"),
        ("mulu0", stated.mulu0, f"*{stress.MOBILITY}"),
    ):
        word = model.parameters.get(name)
        value = word.value if word is not None else ""
        if value != f"'{expected}'":
            raise StressModelsError(
                f"{cell}'s model's instance gives {name}={value or 'nothing'}, "
                f"where the descriptor states {name}='{expected}': {shown}"
            )
        assert word is not None
        written[word.start] = f"{name}='({expected}){joined}'"
    (top,) = header.lines
    (line,) = instance.lines
    return {
        # The default serves a schematic's instances alone, whose sa and sb
        # are 0, so that the guard gives no shift at any scale: the
        # netlister refuses an extracted instance without the scale.
        top: [f"{lines[top].rstrip()} {stress.PARAMETER}=0"],
        line: [
            *stress.lines(coefficients, length_unit_m),
            " ".join(written[start] for start in sorted(written)),
        ],
    }


def _section(text: str, name: str, section: str) -> tuple[int, int, list[str]]:
    """The lines of `text`, the library `name`, and the indices of the
    first line of `section`, after its `.lib`, and of its `.endl`."""
    lines = text.split("\n")
    starts = [
        index
        for index, line in enumerate(lines)
        if (match := _LIB.match(line.strip())) is not None
        and match.group(1).strip("'\"").lower() == section.lower()
    ]
    if len(starts) != 1:
        raise StressModelsError(
            f"{name} defines section {section} {len(starts)} times, not once"
        )
    (start,) = starts
    for end in range(start + 1, len(lines)):
        if _ENDL.match(lines[end].strip()):
            return start + 1, end, lines
        if _LIB.match(lines[end].strip()):
            break
    raise StressModelsError(f"{name}'s section {section} has no .endl")


def transform(
    text: str,
    name: str,
    stated: pdk_pb2.StressSubcircuits,
    cells: Mapping[str, stress.Coefficients],
    length_unit_m: float,
) -> str:
    """`text`, the library `name`, with the estimate written into the
    subcircuit of each of `cells`, by its coefficients, in the section that
    `stated` names, whose cards it reads as ngspice does (see the module's
    docstring)."""
    start, end, lines = _section(text, name, stated.section.section)
    within = lines[start:end]
    try:
        found = spice_cards.read("\n".join(within), includes=False)
    except spice_cards.CardError as error:
        raise StressModelsError(
            f"section {stated.section.section} of {name}: {error}"
        ) from None
    by_name = {cell.lower(): cell for cell in cells}
    counted: dict[str, int] = {}
    edits: dict[int, list[str]] = {}
    index = 0
    while index < len(found):
        words = found[index].text.split()
        cell = by_name.get(words[1].lower()) if len(words) > 1 else None
        if _command(found[index]) != ".subckt" or cell is None:
            index += 1
            continue
        counted[cell] = counted.get(cell, 0) + 1
        close = next(
            (
                at
                for at in range(index + 1, len(found))
                if _command(found[at]) in (".ends", ".subckt")
            ),
            None,
        )
        if close is None or _command(found[close]) != ".ends":
            raise StressModelsError(f"{cell}'s subcircuit in {name} has no .ends")
        ended = found[close].text.split()[1:]
        if ended and ended[0].lower() != cell.lower():
            raise StressModelsError(
                f"{cell}'s subcircuit in {name} ends {ended[0]}: {found[close].text}"
            )
        edits |= _subcircuit(
            found[index:close], within, cell, cells[cell], stated, length_unit_m
        )
        index = close + 1
    wrong = {cell: counted.get(cell, 0) for cell in cells if counted.get(cell, 0) != 1}
    if wrong:
        raise StressModelsError(
            f"section {stated.section.section} of {name} defines "
            + ", ".join(
                f"{cell} {count} times" for cell, count in sorted(wrong.items())
            )
            + ", where each subcircuit of the descriptor's MOSFET classes is "
            "defined once"
        )
    out = lines[:start]
    for at, line in enumerate(within):
        out += edits.get(at, [line])
    return "\n".join(out + lines[end:])


@dataclass
class Stressing:
    """What the copy of the models writes the estimate of the stress into:
    the section that the descriptor names, the coefficients of each of its
    MOSFET classes' cells, and whether a file of the models was that
    library."""

    stated: pdk_pb2.StressSubcircuits
    cells: Mapping[str, stress.Coefficients]
    length_unit_m: float
    written: bool = False

    @staticmethod
    def of(
        descriptor: pdk_pb2.Pdk,
        estimated: Sequence[estimate_part_pb2.EstimatePart],
    ) -> Stressing | None:
        """What `descriptor` and `estimated`, Ledare's estimates of a
        finger's stress that the PDK's models leave out, write into the
        copy: None where the descriptor names no subcircuits and there is
        no estimate."""
        simulation = descriptor.simulation
        stated = simulation.stress_subcircuits
        named = simulation.HasField("stress_subcircuits")
        if not estimated and not named:
            return None
        if not named:
            raise StressModelsError(
                f"{', '.join(e.name for e in estimated)} estimates a finger's "
                "stress, but the descriptor names no subcircuits to write it into "
                "(Simulation.stress_subcircuits)"
            )
        if len(estimated) != 1:
            raise StressModelsError(
                "the descriptor names subcircuits for an estimate of a finger's "
                f"stress, which take one scale, but there are {len(estimated)}: "
                f"{', '.join(e.name for e in estimated) or 'none'}"
            )
        (estimate,) = estimated
        if estimate.WhichOneof("fills") != "stress":
            raise StressModelsError(f"{estimate.name} estimates no finger's stress")
        if not all(
            (stated.section.file, stated.section.section, stated.delvto, stated.mulu0)
        ):
            raise StressModelsError(
                "Simulation.stress_subcircuits needs its library, its section, "
                "and the instance's delvto and mulu0 as the PDK writes them"
            )
        given: dict[tuple[str, str], stress.Coefficients] = {}
        for entry in estimate.stress.classes:
            key = (entry.device_class, entry.polarity)
            if key in given:
                raise StressModelsError(f"{estimate.name} gives {' '.join(key)} twice")
            given[key] = stress.Coefficients(
                kvth0=entry.kvth0_v_m,
                ku0=entry.ku0_m,
                wkvth0=entry.wkvth0_m,
                wku0=entry.wku0_m,
                reference=entry.reference_m,
            )
        cells: dict[str, stress.Coefficients] = {}
        for device_class in descriptor.device_classes:
            for polarity in ("nmos", "pmos"):
                cell = getattr(device_class, polarity).cell
                found = given.pop((device_class.name, polarity), None)
                if found is None:
                    raise StressModelsError(
                        f"{estimate.name} gives no coefficients of "
                        f"{device_class.name} {polarity}, whose subcircuit, {cell}, "
                        "the netlister writes the estimate's scale on"
                    )
                cells[cell] = found
        if given:
            raise StressModelsError(
                f"{estimate.name} gives the coefficients of "
                f"{', '.join(' '.join(k) for k in sorted(given))}, which the "
                "descriptor has no MOSFET class of"
            )
        return Stressing(stated, cells, simulation.length_unit_m)

    def stressed(self, name: str, text: str) -> str | None:
        """`text`, the model file `name`, relative to the PDK's root, with
        the estimate written into its subcircuits (`transform`), or None
        if it isn't the library that the descriptor names."""
        if name != posixpath.normpath(self.stated.section.file):
            return None
        self.written = True
        return transform(text, name, self.stated, self.cells, self.length_unit_m)

    def check(self) -> None:
        """That a file of the models was the library that the descriptor
        names."""
        if not self.written:
            raise StressModelsError(
                f"the descriptor names {self.stated.section.file} for the "
                "subcircuits of the stress, which isn't a model file"
            )
