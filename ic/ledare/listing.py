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
  give.

A test names the checks that it reads, and refuses a line of another. Each
check's test parses its items in its own form, as its failures name a
shortfall: the electromigration test a net and a layer, "vdd: m3"
(ic/ledare/layout/electromigration/report.py, `known_wires`)."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Sequence
from dataclasses import dataclass


@dataclass(frozen=True)
class Entry:
    """An entry of `known_violations`: why the block accepts a shortfall,
    and, for a check that holds a PDK's figure, the worst ratio to it that
    it accepts (`at_most`), None for one that holds none."""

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
