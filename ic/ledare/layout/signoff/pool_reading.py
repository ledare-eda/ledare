"""What the tests of the checks that read the electromigration check's pool
beside the voltage check, the resistor currents' and the high-voltage
wells', share of their verdicts: the verdict on a target's opt-out
(`opt_out_problem`). Apart from the actions' programs, as each test's
verdict is (decisions/verification.md, "No action's program contains a
test's judging code")."""

from __future__ import annotations

from collections.abc import Sequence


def opt_out_problem(
    check: str,
    name: str,
    reads: str,
    declared: Sequence[str],
    no_operating_point: str,
    no_activity: str,
    no_check: str,
    target: str,
) -> str | None:
    """What is wrong with why a target's `unchecked` says that `check`, its
    key (`CHECKS` in ic/ledare/listing.bzl), which people call `name`, has
    nothing to read, `no_check` ("" where it doesn't name the check), given
    what its block's spec declares, as the check's report says: `declared`,
    its DC states and activities, and why it declares none of either. The
    check needs it where nothing declares a DC state or an activity, as the
    use then states no lifetime whose supplies the pool would simulate, and
    refuses it where the spec declares one, at which the check reads
    `reads`, so that it can't go stale, as the voltage test holds its own."""
    hooks = list(declared)
    if hooks and no_check:
        return (
            f"{target}'s unchecked names {check} ({no_check!r}), but its spec "
            f"declares {', '.join(hooks)}, at which the check reads {reads}: "
            "remove it from its BUILD.bazel"
        )
    if not hooks and not no_check:
        why = (
            "has a spec that declares no DC state and no activity "
            f"(no_operating_point={no_operating_point!r}, "
            f"no_activity={no_activity!r})"
            if no_operating_point or no_activity
            else "has no spec"
        )
        return (
            f"{target} {why}, so {name} has nothing to read: its target says "
            f'so, with why, in its BUILD.bazel: unchecked = {{"{check}": "why"}}'
        )
    return None
