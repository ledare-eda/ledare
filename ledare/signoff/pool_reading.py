"""What the tests of the checks that read the electromigration check's pool
share of their verdicts, the electromigration check's own, the voltage
check's, the resistor currents', the high-voltage wells', the poly checks',
the hot carrier check's and the diode bias check's: what the target lists
for a check, from the test's `--listed` arguments (`read`); the verdict
on a target's opt-out, the electromigration check's, which each of the
others follows (`OPT_OUT`), by the check's key, what it reads and whether
the block has what the check holds (`opt_out_problem`); and the verdict
where the opt-out or the block's want of what the check holds decides it
(`opt_out_verdict`). Apart from the actions' programs, as each test's
verdict is (decisions/verification.md, "No action's program contains a
test's judging code")."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Protocol

from ledare import listing

# The check whose `unchecked` entry is the opt-out of every check that
# reads its pool, its own and each other's that follows it
# (`opt_out_follows` in `CHECKS`, ledare/listing.bzl, which pool_reading_test
# holds this to): the pool simulates nothing where nothing declares a DC
# state or an activity, so that none of them has anything to read. The
# extraction gives each follower's file that entry's reason, which `read`
# returns as its own (decisions/verification.md, "The checks that read the
# electromigration check's pool, ...").
OPT_OUT = "electromigration"


def read(
    listed_arguments: Sequence[str],
    check: str,
) -> tuple[dict[str, listing.Entry], str]:
    """`(entries, no_check)` for `check` from extracted `--listed` arguments:
    its entries, and why the target's opt-out says that it has nothing to
    read, "" where it doesn't, the electromigration check's entry's of a
    check that follows it, as the extraction gives its file."""
    listed_entries, listed_unchecked = listing.listed(listed_arguments, (check,))
    return listed_entries[check], listed_unchecked.get(check, "")


class Declared(Protocol):
    """A report of a check that reads the pool: what the block's spec
    declares and refuses, as the check's action records it, of which cell
    and process, and why the check has nothing to read, which the test
    marks for the target's opt-out."""

    @property
    def cell(self) -> str: ...

    @property
    def declared(self) -> Sequence[str]: ...

    @property
    def no_operating_point(self) -> str: ...

    @property
    def no_activity(self) -> str: ...

    @property
    def pdk(self) -> str: ...

    unchecked: str


# What an opt-out's refusal asks of the target's exceptions file, which
# several targets may share, an entry without `target` being each of theirs.
_REMOVE = (
    "remove it from its exceptions file, or, where the file's other targets "
    "keep it, narrow its entry's `target` to them"
)


def opt_out_problem(
    report: Declared,
    check: str,
    reads: str,
    *,
    target: str,
    no_check: str,
    absent: str = "",
    unanswered: bool = False,
) -> str | None:
    """What is wrong with why a target's `unchecked` says that `check`, its
    key (`CHECKS` in ledare/listing.bzl), has nothing to read, `no_check`
    ("" where it doesn't), given whether the block has what the check
    holds, and what its spec declares, as `report` says. The opt-out is the
    electromigration check's entry (`OPT_OUT`), which each other check of
    its pool follows. Where the block has none of what the check holds
    (`absent` names it, "MOSFET", as the check's reading finds from the
    report's count), the check has nothing to judge, whatever the spec
    declares, and the opt-out is no concern of its own. Else the check
    needs it where nothing declares a DC state or an activity (`declared`,
    and why it declares none of either), as the use then states no lifetime
    whose supplies the pool would simulate, but where the PDK answers the
    hazard unchecked (`unanswered`), whose line is then the PDK's, whatever
    the target lists; and refuses it where the spec declares one, at which
    the check reads `reads`, so that it can't go stale. A report without
    declarations and refusals is of a block without a spec, as a spec that
    neither declares nor refuses a hook fails when its class is defined.
    Its advice holds for an exceptions file that several targets share,
    where an entry without `target` is each of theirs: the entry that it
    gives names the target, and the one that it would have removed may
    stay for the others."""
    if absent:
        return None
    # The name by which the target's exceptions file names it, "block"
    # of "//t:block", and "t" of "//t".
    name = target.rpartition(":" if ":" in target else "/")[2]
    hooks = list(report.declared)
    own = check == OPT_OUT
    if hooks and no_check:
        follows = "" if own else f", which the {check} check follows"
        reader = "the check" if own else f"the {check} check"
        return (
            f"{target}'s unchecked names {OPT_OUT} ({no_check!r}){follows}, but "
            f"its spec declares {', '.join(hooks)}, at which {reader} reads "
            f"{reads}: " + _REMOVE
        )
    if not hooks and not no_check and not unanswered:
        why = (
            "has a spec that declares no DC state and no activity "
            f"(no_operating_point={report.no_operating_point!r}, "
            f"no_activity={report.no_activity!r})"
            if report.no_operating_point or report.no_activity
            else "has no spec"
        )
        follows = (
            ""
            if own
            else f", by the {OPT_OUT} check's opt-out, which the {check} check follows"
        )
        return (
            f"{target} {why}, so the {check} check has nothing to read: its "
            f"target says so, with why, in its exceptions file{follows}: "
            f'unchecked {{ check: "{OPT_OUT}" target: "{name}" why: "<why>" }}'
        )
    return None


def opt_out_verdict(
    report: Declared,
    check: str,
    reads: str,
    *,
    target: str,
    no_check: str,
    listed: Sequence[str],
    absent: str = "",
    unanswered: bool = False,
) -> list[str] | None:
    """What fails `report`, which `target`'s action wrote, where its target's
    opt-out or the block's want of what the check holds decides it,
    whatever was measured: what is wrong with the opt-out (`no_check`, why
    the electromigration check's `unchecked` entry says that `check`, by
    its key, has nothing to read; `opt_out_problem`, by what the check
    `reads`, what the block has none of, `absent`, and whether the PDK
    answers the hazard unchecked, `unanswered`); where the block has none
    of what the check holds, each of `listed`, the target's entries of
    `known_violations` for the check, as nothing is at risk; else, where
    the target opts out or the action found nothing to read (the report's
    `unchecked`), each of `listed`, which the check doesn't measure,
    marking `report` unchecked for the opt-out's reason. None where the
    check's findings decide it."""
    if absent:
        return [
            f"the target lists {item} for {check}, but {report.cell} has no "
            f"{absent} on {report.pdk}: remove it"
            for item in listed
        ]
    problem = opt_out_problem(
        report,
        check,
        reads,
        target=target,
        no_check=no_check,
        unanswered=unanswered,
    )
    if problem is not None:
        return [problem]
    if no_check:
        report.unchecked = no_check
    if report.unchecked:
        return [
            f"known_violations lists {item}, which the check doesn't measure "
            f"on {report.pdk}: {report.unchecked}"
            for item in listed
        ]
    return None
