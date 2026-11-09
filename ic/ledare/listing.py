"""What a block lists for its checks in its BUILD.bazel, as a check's test
reads it from its arguments, which BUILD writes from the block's
LedareBlockInfo (ic/ledare/listing.bzl), each line naming its check, so
that a test may read several:

- the block's entries of `known_violations` on the process,
  `--known=<check>|<item>|<at_most>|<why>` (`known`);
- why its target's `unchecked` says that a check has nothing to read,
  `--unchecked=<check>|<why>` (`unchecked`);
- a parent's children's own entries,
  `--known-child=<target>|<check>|<item>|<at_most>|<why>`
  (`known_children`);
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
(ic/ledare/signoff/electromigration/report.py, `known_wires`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass


@dataclass(frozen=True)
class Entry:
    """A listed shortfall's reason and optional pin. For a PDK figure,
    `at_most` bounds its ratio; for redundant cuts and Us of diffusion it
    is their exact count. Rules and guidelines arrive through separate
    BUILD attributes."""

    why: str
    at_most: float | None = None


def _check(flag: str, argument: str, check: str, checks: Collection[str]) -> None:
    if check not in checks:
        raise ValueError(
            f"{flag}={argument} names {check!r}, which this test doesn't read: "
            f"it reads {', '.join(sorted(checks))}"
        )


def known(
    arguments: Sequence[str], checks: Collection[str]
) -> dict[str, dict[str, Entry]]:
    """`--known` arguments, "<check>|<item>|<at_most>|<why>", `at_most` empty
    for a check that holds no figure, by check, then item: a key for each
    of `checks`, the checks that the test reads, which no argument may go
    beyond. An item has no `|`, which the BUILD file refuses, and a reason
    may hold any."""
    found: dict[str, dict[str, Entry]] = {check: {} for check in checks}
    for argument in arguments:
        fields = argument.split("|", 3)
        if len(fields) != 4:
            raise ValueError(f"--known={argument} isn't <check>|<item>|<at_most>|<why>")
        check, item, at_most, why = fields
        _check("--known", argument, check, checks)
        if item in found[check]:
            raise ValueError(f"--known lists {check}'s {item} twice")
        found[check][item] = Entry(why, float(at_most) if at_most else None)
    return found


def known_children(
    arguments: Sequence[str], checks: Collection[str]
) -> dict[str, dict[str, dict[str, Entry]]]:
    """`--known-child` arguments, "<target>|<check>|<item>|<at_most>|<why>",
    a parent's children's own entries, by the child's target, then as
    `known` gives them."""
    by_target: dict[str, list[str]] = defaultdict(list)
    for argument in arguments:
        target, _, rest = argument.partition("|")
        by_target[target].append(rest)
    return {target: known(rest, checks) for target, rest in by_target.items()}


def unchecked(arguments: Sequence[str], checks: Collection[str]) -> dict[str, str]:
    """`--unchecked` arguments, "<check>|<why>", why each check that the
    target opts out of has nothing to read, by check, each one of `checks`,
    the checks that the test reads."""
    found: dict[str, str] = {}
    for argument in arguments:
        check, separator, why = argument.partition("|")
        if not separator:
            raise ValueError(f"--unchecked={argument} isn't <check>|<why>")
        _check("--unchecked", argument, check, checks)
        if check in found:
            raise ValueError(f"--unchecked names {check} twice")
        found[check] = why
    return found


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
