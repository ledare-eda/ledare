# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Estimate kinds, line-break checks, and the BUILD-time `unsimulated` attribute.

Which sign-off checks, matching rules, and estimates a PDK declares lives on
each PDK's `ledare_pdk` target (`PdkInfo`, compiled into `ledare.PdkList` in
`ledare/pdk/list.proto`). Item validation and extraction per check live in
`ledare/exceptions/`.

`unsimulated = {"<kind>": "why"}` names simulations that the target's spec
checks leave out, Monte Carlo's and the gradients' (`UNSIMULATED`), which
their actions don't run, so it reaches them, the kinds alone;
`unsimulated_problems` is what loading a BUILD file fails on
(`check_unsimulated`), and `unsimulated_arguments` the lines of the tables
and views that say why.

`ESTIMATE_KINDS` names the kinds of what a target takes of a PDK package's
estimates (`estimate_decline`, `estimate_override` in ledare/exceptions.proto)
that simulations or answers compiles read without reasons (`mismatch`,
`planned`, `stress`); exceptions extraction validates those entries against
each PDK's compiled `ledare.PdkList`.
"""

# ledare.bzl, the PDK packages, and the fixtures of Ledare's own tests load it.
visibility("//ledare/...")

# What Python's `str.splitlines()`, with which argparse reads a file of
# arguments, breaks a line at, by name. A Starlark string is bytes, so the
# last three are their UTF-8 encodings.
LINE_BREAKS = {
    "\n": "a line feed",
    "\013": "a line tabulation",
    "\014": "a form feed",
    "\r": "a carriage return",
    "\034": "a file separator",
    "\035": "a group separator",
    "\036": "a record separator",
    "\302\205": "a next line (U+0085)",
    "\342\200\250": "a line separator (U+2028)",
    "\342\200\251": "a paragraph separator (U+2029)",
}

def _line_break(text):
    """The name of the first character in `text` that breaks a line, or None."""
    for character, name in LINE_BREAKS.items():
        if character in text:
            return name
    return None

# The simulations that a target's spec checks may leave out, by the key of
# `unsimulated` on `ledare_block` and `ledare_variant`, each the bench that
# a test of the spec declares to ask for them (docs/bench_format.md): a
# population of Monte Carlo samples, `monte_carlo(...)`, and the gradients'
# cases, `gradients(...)`. The runner, which plans the checks' simulations and
# writes their reports, runs none of the tests that declare one of those
# that the target names (`UNSIMULATED` in ledare/spec/runner/plan.rs, and
# the tables' words in ledare/spec/reading.py's, which have the same keys,
# as //ledare/spec:unsimulated_kinds_test checks of the tables'). Each is given with its
# name in the messages that refuse an unfinished target's use, in the
# order that they name them (`unsimulated_words`).
_UNSIMULATED_WORDS = [
    ("monte_carlo", "Monte Carlo"),
    ("gradients", "gradients"),
]

UNSIMULATED = [kind for kind, _ in _UNSIMULATED_WORDS]

def unsimulated_words(unsimulated):
    """The kinds of `unsimulated`, in words: "Monte Carlo and gradients"."""
    return " and ".join([words for kind, words in _UNSIMULATED_WORDS if kind in unsimulated])

# The kinds of what a target takes of a PDK package's estimates that an action
# reads, each a file of its extraction per process, `<pdk>/<kind>_estimates.binpb`
# (`TakenEstimates` in ledare/exceptions.proto), which holds the names that it
# declines and its figures, without reasons, and is empty for a target that
# takes none or has no exceptions file, so that a path or a byte of what a
# simulation reads changes only with what it reads: `mismatch`, which the
# spec checks' planning, the symmetry check's and the sweep deal; `stress`,
# which the spec checks' extracted fingers take; and `planned`, what the
# pool's planning reads (`plans`), which the target's answers files are
# compiled from (`_planned_answers` in ledare/ledare.bzl).
ESTIMATE_KINDS = ["mismatch", "planned", "stress"]

def _reason_problem(why):
    """What is wrong with `why`, a reason, or None."""
    if type(why) != "string":
        return "isn't a string"
    if not why.strip():
        return "is blank"
    line_break = _line_break(why)
    if line_break:
        return "has %s, which would end its line of its test's arguments" % line_break
    return None

def unsimulated_problems(name, unsimulated, spec = True):
    """What is wrong with `name`'s `unsimulated`, what its checks leave out.

    It is a dict from a key of `UNSIMULATED` to why the target leaves them
    out, which mustn't be blank or break a line, as it is a line of the
    arguments of the tables that say so; only of a target with a spec,
    whose checks would leave them out. That the spec has a test of each
    kind that it names, so that a kind can't outlive its tests, only the
    spec checks' runner can tell: it fails to plan where one has none
    (ledare/spec/runner/plan.rs).

    Args:
      name: The block's or the variant's name.
      unsimulated: Its `unsimulated`.
      spec: Whether it has a spec. A variant's block has one, or the
        variant fails to build.

    Returns:
      A list of problems, each naming the attribute, the target and where;
      empty for none.
    """
    if unsimulated and not spec:
        return ["unsimulated: %s has no spec, whose checks would leave out %s" % (name, ", ".join(sorted(unsimulated)))]
    problems = []
    for kind, why in sorted(unsimulated.items()):
        where = "unsimulated: %s's %s" % (name, kind)
        if kind not in UNSIMULATED:
            problems.append("%s is no simulation that a spec check leaves out; those are %s" % (where, ", ".join(sorted(UNSIMULATED))))
            continue
        problem = _reason_problem(why)
        if problem:
            problems.append("%s has a why that %s" % (where, problem))
    return problems

def check_unsimulated(name, unsimulated, spec = True):
    """Fails, naming each problem, unless `name`'s `unsimulated` is well formed.

    `ledare_block` and `ledare_variant` call it when their BUILD file
    loads (`unsimulated_problems`).
    """
    problems = unsimulated_problems(name, unsimulated, spec = spec)
    if problems:
        fail("\n".join(problems))

def unsimulated_arguments(unsimulated):
    """A table's or view's `--unsimulated` arguments: what the spec checks leave out.

    Each is `--unsimulated=<kind>|<why>`, by kind, for the sign-off and
    qualification tables, the sign-off view's manual data action
    (`name_<pdk>_signoff_data`), and the bench and verification views
    (`name_<pdk>_bench_view`, `name_<pdk>_prelayout_verification_view`,
    `name_<pdk>_verification_view`), which say what the target leaves out and
    why; the spec checks' actions get the kinds alone (the runner's
    `--unsimulated`, ledare/spec/simulation.bzl and report.bzl), so that an
    edit of a reason reruns no check's action.

    Args:
      unsimulated: A LedareBlockInfo's `unsimulated`, or a dict like it.

    Returns:
      A list of arguments.
    """
    return ["--unsimulated=%s|%s" % (kind, why) for kind, why in sorted(unsimulated.items())]
