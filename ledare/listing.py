"""What a block lists for its checks, as a check's test reads it from its
arguments, which BUILD writes from the block's LedareBlockInfo:

- the block's extracted `CheckExceptions` binary files on the process,
  `--listed=<check>|<rlocation>` (`listed`);
- a parent's children's extracted `CheckExceptions` binary files,
  `--listed-child=<target>|<check>|<rlocation>` (`listed_children`);
- Ledare's estimates that the block declines, which are no check's,
  `--declined-estimate=<estimate>|<why>` (`declined`), and those that it
  gives its own figure for, `--estimate-override=<pdk>|<estimate>|<why>`
  (`overridden`), whose names and values the actions get, and the reports
  give, of a model's data; of a check's figures, which no action gets, the
  block's own figures, `--estimate-figure=<pdk>|<estimate>|<figure>|<value>`
  (`figures`);
- its own figures for the transients of a class of its devices, in place
  of the voltage figures that hold them at DC, which are no check's
  listing either, as each states the figure that holds the items and
  accepts no shortfall,
  `--transient-figure=<pdk>|<class>|<peak>|<duty>|<why>`
  (`transient_figures`).

A test names the checks that it reads, and refuses a line of another. Each
check's test parses its items in its own form, as its failures name a
shortfall: the electromigration test a net and a layer, "vdd: m3"
(ledare/signoff/electromigration/report.py, `known_wires`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from ledare import exceptions_pb2


@dataclass(frozen=True)
class Entry:
    """A listed shortfall's reason and optional pin. For a PDK figure,
    `at_most` bounds its ratio; for redundant cuts and Us of diffusion it
    is their exact count."""

    why: str
    at_most: float | None = None


def _check(flag: str, argument: str, check: str, checks: Collection[str]) -> None:
    if check not in checks:
        raise ValueError(
            f"{flag}={argument} names {check!r}, which this test doesn't read: "
            f"it reads {', '.join(sorted(checks))}"
        )


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _read_check_exceptions(
    rlocation: str,
    check: str,
    locate: Callable[[str], Path],
) -> exceptions_pb2.CheckExceptions:
    message = exceptions_pb2.CheckExceptions()
    try:
        path = locate(rlocation)
        raw = path.read_bytes()
    except OSError as error:
        raise ValueError(
            f"cannot read CheckExceptions for {check} from {rlocation}: {error}"
        ) from error
    try:
        message.ParseFromString(raw)
    except DecodeError as error:
        raise ValueError(
            f"corrupt CheckExceptions for {check} in {path}: {error}"
        ) from error
    return message


def listed(
    arguments: Sequence[str],
    checks: Collection[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> tuple[dict[str, dict[str, Entry]], dict[str, str]]:
    """`--listed` arguments, "<check>|<rlocation>", each naming an extracted
    `CheckExceptions` binary file for one check. Returns `(entries, unchecked)`
    with a key in `entries` for each check in `checks` (empty when absent) and
    `unchecked` mapping checks that opted out to their reason."""
    entries: dict[str, dict[str, Entry]] = {check: {} for check in checks}
    opted_out: dict[str, str] = {}
    seen: set[str] = set()
    for argument in arguments:
        check, separator, rlocation = argument.partition("|")
        if not separator or not rlocation:
            raise ValueError(f"--listed={argument} isn't <check>|<rlocation>")
        _check("--listed", argument, check, checks)
        if check in seen:
            raise ValueError(f"--listed names {check} twice")
        seen.add(check)
        message = _read_check_exceptions(rlocation, check, locate)
        if message.check != check:
            raise ValueError(
                f"--listed={argument} names {check}, but {rlocation} is for "
                f"{message.check!r}"
            )
        for item in message.items:
            if item.name in entries[check]:
                raise ValueError(
                    f"--listed={argument} lists {check}'s {item.name} twice"
                )
            entries[check][item.name] = Entry(
                item.why, item.at_most if item.HasField("at_most") else None
            )
        if message.HasField("unchecked_why"):
            opted_out[check] = message.unchecked_why
    return entries, opted_out


def listed_children(
    arguments: Sequence[str],
    checks: Collection[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> tuple[dict[str, dict[str, dict[str, Entry]]], dict[str, dict[str, str]]]:
    """`--listed-child` arguments, "<target>|<check>|<rlocation>", a parent's
    children's extracted `CheckExceptions` binary files, by the child's target:
    returns `(entries_by_target, unchecked_by_target)`."""
    by_target: dict[str, list[str]] = defaultdict(list)
    for argument in arguments:
        target, separator, rest = argument.partition("|")
        if not separator or not target:
            raise ValueError(
                f"--listed-child={argument} isn't <target>|<check>|<rlocation>"
            )
        by_target[target].append(rest)
    entries_by_target: dict[str, dict[str, dict[str, Entry]]] = {}
    unchecked_by_target: dict[str, dict[str, str]] = {}
    for target, rest in by_target.items():
        target_entries, target_unchecked = listed(rest, checks, locate=locate)
        entries_by_target[target] = target_entries
        if target_unchecked:
            unchecked_by_target[target] = target_unchecked
    return entries_by_target, unchecked_by_target


def declined(arguments: Sequence[str]) -> dict[str, str]:
    """`--declined-estimate` arguments, "<estimate>|<why>", why the block
    declines each of Ledare's estimates that it declines, by estimate."""
    found: dict[str, str] = {}
    for argument in arguments:
        estimate, separator, why = argument.partition("|")
        if not separator or not estimate:
            raise ValueError(f"--declined-estimate={argument} isn't <estimate>|<why>")
        if estimate in found:
            raise ValueError(f"--declined-estimate names {estimate} twice")
        found[estimate] = why
    return found


def overridden(arguments: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--estimate-override` arguments, "<pdk>|<estimate>|<why>", why the
    block gives its own figure in place of each of Ledare's estimates that
    it overrides, by PDK, then estimate."""
    found: dict[str, dict[str, str]] = defaultdict(dict)
    for argument in arguments:
        fields = argument.split("|", 2)
        if len(fields) != 3 or not fields[0] or not fields[1]:
            raise ValueError(
                f"--estimate-override={argument} isn't <pdk>|<estimate>|<why>"
            )
        pdk, estimate, why = fields
        if estimate in found[pdk]:
            raise ValueError(f"--estimate-override names {estimate} on {pdk} twice")
        found[pdk][estimate] = why
    return dict(found)


@dataclass(frozen=True)
class Taken:
    """What a block takes of Ledare's estimates of a check's figures on a
    process, as its check's test reads it: why it declines each that it
    declines, by estimate (`declined`), and why it gives its own figures in
    place of each that it overrides, and those figures, by estimate, then
    figure, "" where the estimate has one (`overridden`, `figures`)."""

    declined: dict[str, str]
    overridden: dict[str, str]
    figures: dict[str, dict[str, float]]

    def of(self, names: Collection[str]) -> Taken:
        """What the block takes of the estimates of `names` alone, as the
        test of a check that reads them gets it."""
        return Taken(
            {n: why for n, why in self.declined.items() if n in names},
            {n: why for n, why in self.overridden.items() if n in names},
            {n: given for n, given in self.figures.items() if n in names},
        )


def taken(
    declined_arguments: Sequence[str],
    overridden_arguments: Sequence[str],
    figure_arguments: Sequence[str],
    pdk: str,
) -> Taken:
    """What the block takes of Ledare's estimates on `pdk`, from its
    `--declined-estimate`, `--estimate-override` and `--estimate-figure`
    arguments. Raises ValueError where a figure has no override; an
    override of a model's data has none, its value the reports'."""
    found = figures(figure_arguments).get(pdk, {})
    whys = overridden(overridden_arguments).get(pdk, {})
    stray = sorted(set(found) - set(whys))
    if stray:
        raise ValueError(
            f"{', '.join(stray)} on {pdk} has a figure without its --estimate-override"
        )
    return Taken(declined(declined_arguments), whys, found)


def figures(arguments: Sequence[str]) -> dict[str, dict[str, dict[str, float]]]:
    """`--estimate-figure` arguments, "<pdk>|<estimate>|<figure>|<value>",
    the block's own figures in place of Ledare's estimates of a check's
    figures, by PDK, then estimate, then figure, "" of an estimate that has
    one."""
    found: dict[str, dict[str, dict[str, float]]] = defaultdict(
        lambda: defaultdict(dict)
    )
    for argument in arguments:
        fields = argument.split("|")
        if len(fields) != 4 or not fields[0] or not fields[1]:
            raise ValueError(
                f"--estimate-figure={argument} isn't <pdk>|<estimate>|<figure>|<value>"
            )
        pdk, estimate, figure, value = fields
        if figure in found[pdk][estimate]:
            raise ValueError(
                f"--estimate-figure names {estimate}'s {figure or 'figure'} on "
                f"{pdk} twice"
            )
        found[pdk][estimate][figure] = float(value)
    return {pdk: dict(by) for pdk, by in found.items()}


def stale(taken: Taken, held: Mapping[str, int], check: str, pdk: str) -> list[str]:
    """What is wrong with what a target takes of Ledare's estimates that
    `check`'s report says it held, `held`, by estimate, each with how many
    items the check held to it: a decline or an override of one that the
    check held nothing to, or that it didn't hold at all, as nothing in the
    block rests on it (decisions/blocks.md, "A block declines one of
    Ledare's estimates ...")."""
    problems = []
    for name in sorted({**taken.declined, **taken.overridden}):
        how = "declines" if name in taken.declined else "overrides"
        if name not in held:
            problems.append(
                f"the target {how} {name} on {pdk}, which the {check} check didn't "
                "hold: remove it"
            )
        elif not held[name]:
            problems.append(
                f"the target {how} {name} on {pdk}, but the {check} check held "
                "nothing in the block to it: remove it"
            )
    return problems


@dataclass(frozen=True)
class TransientFigure:
    """A block's own figure for the transients of a class of its devices,
    in place of the voltage figures that hold them at DC: `peak`, the most
    that a value may be as a ratio to the figure that holds it at DC, above
    1, and `duty`, the most of a period that it may stay past that figure, a
    fraction, with why the block gives it (decisions/verification.md, "A
    block may hold its devices' transients to a figure of its own, ...")."""

    peak: float
    duty: float
    why: str


def transient_figures(
    arguments: Sequence[str],
) -> dict[str, dict[str, TransientFigure]]:
    """`--transient-figure` arguments, "<pdk>|<class>|<peak>|<duty>|<why>",
    the block's own figures for its devices' transients, by PDK, then device
    class."""
    found: dict[str, dict[str, TransientFigure]] = defaultdict(dict)
    for argument in arguments:
        fields = argument.split("|", 4)
        if len(fields) != 5 or not fields[0] or not fields[1]:
            raise ValueError(
                f"--transient-figure={argument} isn't <pdk>|<class>|<peak>|<duty>|<why>"
            )
        pdk, device_class, peak, duty, why = fields
        if device_class in found[pdk]:
            raise ValueError(f"--transient-figure names {device_class} on {pdk} twice")
        found[pdk][device_class] = TransientFigure(float(peak), float(duty), why)
    return dict(found)
