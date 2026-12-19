# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the cases reach each message of validation and of the floating
gates, so that the parity holds the Rust's words of each: a message that
no case reaches would leave every parity test green while the Rust lacks
its check (proposals/done/procedural_schematics.md, "The parity").

A message's site is a statement of validate.py or floating.py that adds
problems or raises: a `problems.append`, `found.append`, `extend` or `+=`
of either, or a `raise`, which the test finds in the sources' syntax trees.
It runs Python's validation on each package of the corpus, the cases'
test's, tracing the lines of the two files, and fails on a site that no
package reaches, but those of `_EXEMPT`, each with why no input reaches it.
A site whose words take several forms by its values states each form of
them in `_VARIANTS`, which a problem of the corpus is to take, but those
that `_EXEMPT_VARIANTS` names, each with why. An exemption of a site that
the corpus reaches, or that names no site or no form, fails too, so that
the lists stay true.

Usage (`messages_test` in ledare/circuit/parity/BUILD.bazel):

    messages_test --package=<package.binpb> ...

each path in the runfiles.
"""

from __future__ import annotations

import argparse
import ast
import inspect
import re
import sys
import unittest
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from types import FrameType, ModuleType
from typing import Any

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2, floating, validate

# The packages of the corpus, by their paths in the runfiles.
PACKAGES: list[str] = []

# The modules whose messages the cases are to reach.
_SOURCES: tuple[ModuleType, ...] = (validate, floating)

# The names of the lists of problems that a function adds to.
_PROBLEMS = frozenset({"problems", "found"})


@dataclass(frozen=True)
class Site:
    """A statement that adds problems or raises."""

    # The source's file name, "validate.py".
    file: str
    # The function that holds it, "_check_cycles.visit" for an inner one.
    function: str
    first: int
    last: int
    # The statement, as `ast.unparse` writes it.
    text: str

    def __str__(self) -> str:
        return f"{self.file}:{self.first} in {self.function}: {self.text}"


def _adds(statement: ast.stmt) -> bool:
    """Whether `statement` adds problems or raises."""
    match statement:
        case ast.Raise():
            return True
        case ast.AugAssign(target=ast.Name(id=name), op=ast.Add()):
            return name in _PROBLEMS
        case ast.Expr(
            value=ast.Call(
                func=ast.Attribute(value=ast.Name(id=name), attr="append" | "extend")
            )
        ):
            return name in _PROBLEMS
        case _:
            return False


def sites(file: str, source: str) -> list[Site]:
    """Each site of `source`, the text of `file`, in its order."""
    found: list[Site] = []

    def visit(node: ast.AST, function: str) -> None:
        for child in ast.iter_child_nodes(node):
            if isinstance(child, ast.FunctionDef | ast.AsyncFunctionDef):
                inner = f"{function}.{child.name}" if function else child.name
                visit(child, inner)
                continue
            if isinstance(child, ast.stmt) and _adds(child):
                found.append(
                    Site(
                        file,
                        function or "<module>",
                        child.lineno,
                        child.end_lineno or child.lineno,
                        ast.unparse(child),
                    )
                )
            visit(child, function)

    visit(ast.parse(source), "")
    return found


@dataclass(frozen=True)
class Key:
    """A site, by its file, its function and words of its statement, which
    stay where its lines move."""

    file: str
    function: str
    words: str

    def find(self, among: Sequence[Site]) -> list[Site]:
        return [
            site
            for site in among
            if (site.file, site.function) == (self.file, self.function)
            and self.words in site.text
        ]


# The sites that no input of the library's callers reaches, each with why.
_EXEMPT: dict[Key, str] = {
    Key("validate.py", "_unit", "raise ValueError"): (
        "`_check_group` gives `_unit` only MOSFETs, PDK resistors and PDK "
        "capacitors: `_matchable` refuses another kind first, and a device of "
        "no kind is skipped before it"
    ),
    Key("validate.py", "validate", "raise CircuitError"): (
        "`validate` raises `problems`' own result, which the parity answers; "
        "circuit's tests hold the Rust's `validate`"
    ),
}

# The forms of the words of a site whose words take several by its values,
# each a pattern that one problem of the corpus is to match whole.
_FLOATING = r"\S+: {portless}no port reaches {nets} through MOSFET channels or resistors, {so} the {gates} on {it} {floats}"
_PORTED = {"portless": "", "so": "so"}
_PORTLESS = {"portless": "the module has no ports, so ", "so": "and"}
_ONE = {"nets": r"net \S+", "it": "it"}
_SEVERAL = {"nets": r"nets .+ and \S+", "it": "them"}
_GATE = {"gates": r"gate of \S+", "floats": "floats"}
_GATES = {"gates": r"gates of .+ and \S+", "floats": "float"}


def _floating(*forms: dict[str, str]) -> str:
    values = {key: value for form in forms for key, value in form.items()}
    return _FLOATING.format(**values)


_CLASSIFIED = ("sensitive", "aggressor", "speed_critical", "resistance_critical")

_VARIANTS: dict[Key, dict[str, str]] = {
    Key("floating.py", "gates", "no port reaches"): {
        "a net and a gate": _floating(_PORTED, _ONE, _GATE),
        "a net and gates": _floating(_PORTED, _ONE, _GATES),
        "nets and a gate": _floating(_PORTED, _SEVERAL, _GATE),
        "nets and gates": _floating(_PORTED, _SEVERAL, _GATES),
        "no ports, a net and a gate": _floating(_PORTLESS, _ONE, _GATE),
        "no ports, a net and gates": _floating(_PORTLESS, _ONE, _GATES),
        "no ports, nets and a gate": _floating(_PORTLESS, _SEVERAL, _GATE),
        "no ports, nets and gates": _floating(_PORTLESS, _SEVERAL, _GATES),
    },
    Key("validate.py", "_check_netlist", "{kind} refers to unknown net"): {
        kind: rf"\S+: {kind} refers to unknown net .+" for kind in _CLASSIFIED
    },
    Key("validate.py", "_check_netlist", "{kind} net {spelled(net)} is a supply"): {
        kind: rf"\S+: {kind} net .+ is a supply or ground" for kind in _CLASSIFIED
    },
    Key("validate.py", "_check_netlist", "electrical.exclusion_errors"): {
        "capacitance": r"\S+: capacitance exclusions need capacitance enabled",
        "unknown net": r"\S+: capacitance exclusion refers to unknown net .+",
        "distinct": r"\S+: capacitance exclusion needs two distinct nets",
    },
    Key("validate.py", "problems", "found.append(f'{module.name}: {error}')"): {
        "no comparison": r"\S+: capacitance exclusion .+, .+ has no mirror comparison",
        "own image": r"\S+: capacitance exclusion .+, .+ is its own mirror image",
        "outside": r"\S+: capacitance exclusion .+, .+ is outside the selected nets",
    },
    Key("validate.py", "_check_group", "is {article} {what}"): {
        "an": r"\S+: matched group \S+: \S+ is an .+; a group's members are .+",
        "a": r"\S+: matched group \S+: \S+ is a .+; a group's members are .+",
    },
    Key("validate.py", "_check_dummy_switch", "the {role} {name} is {what}"): {
        f"{role}, {what}": rf"\S+: dummy switch .+: the {role} \S+ is {pattern}, not a MOSFET"
        for role in ("dummy", "switch")
        for what, pattern in (("an instance", "an instance"), ("a kind", r"[a-z_]+"))
    },
    Key("validate.py", "_check_differential_pair", "{name} is {what}"): {
        what: rf"\S+: differential pair .+: \S+ is {pattern}, not a MOSFET"
        for what, pattern in (("an instance", "an instance"), ("a kind", r"[a-z_]+"))
    },
}

# The forms of `_VARIANTS` that no input gives, each with why.
_EXEMPT_VARIANTS: dict[tuple[Key, str], str] = {
    (Key("floating.py", "gates", "no port reaches"), form): (
        "a part lists only the nets that gates are on, each of which has one, "
        "so a part of several nets has several gates"
    )
    for form in ("nets and a gate", "no ports, nets and a gate")
}


@dataclass(frozen=True)
class Reached:
    """What the corpus reaches: each line of the sources that it runs, by
    file name, and each problem that validation finds in it."""

    lines: frozenset[tuple[str, int]]
    problems: tuple[str, ...]


def reached(
    packages: Sequence[circuit_pb2.Package],
    call: Callable[[circuit_pb2.Package], list[str]] = validate.problems,
) -> Reached:
    """What `call`, validation's problems, reaches of the sources on each of
    `packages`. Its KeyError and ValueError, which the parity answers as
    MISSING and UNSUPPORTED, end that package's alone."""
    files = {Path(inspect.getfile(module)).name for module in _SOURCES}
    lines: set[tuple[str, int]] = set()

    def local(frame: FrameType, event: str, _: object) -> Any:
        if event == "line":
            lines.add((Path(frame.f_code.co_filename).name, frame.f_lineno))
        return local

    def calls(frame: FrameType, event: str, _: object) -> Any:
        # Only these files' lines: the other calls take no line's trace.
        if Path(frame.f_code.co_filename).name in files:
            return local
        return None

    problems: list[str] = []
    previous = sys.gettrace()
    sys.settrace(calls)
    try:
        for package in packages:
            try:
                problems += call(package)
            except (KeyError, ValueError):
                continue
    finally:
        sys.settrace(previous)
    return Reached(frozenset(lines), tuple(problems))


def unreached(among: Sequence[Site], found: Reached) -> list[Site]:
    """Each of `among` that no line that `found` reaches is in."""
    return [
        site
        for site in among
        if not any(
            (site.file, line) in found.lines
            for line in range(site.first, site.last + 1)
        )
    ]


def _sources() -> list[Site]:
    return [
        site
        for module in _SOURCES
        for site in sites(Path(inspect.getfile(module)).name, inspect.getsource(module))
    ]


def _located(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(located)


class CorpusTest(unittest.TestCase):
    sites: list[Site]
    found: Reached

    @classmethod
    def setUpClass(cls) -> None:
        packages = [
            circuit_pb2.Package.FromString(_located(path).read_bytes())
            for path in PACKAGES
        ]
        cls.sites = _sources()
        cls.found = reached(packages)

    def test_the_corpus_has_packages_and_the_sources_sites(self) -> None:
        self.assertTrue(PACKAGES, "no --package given")
        # Each source has its own, validation's above 70.
        self.assertGreater(sum(s.file == "validate.py" for s in self.sites), 70)
        self.assertTrue(any(s.file == "floating.py" for s in self.sites))

    def test_each_site_is_reached_but_the_exempt(self) -> None:
        exempt = {site for key in _EXEMPT for site in key.find(self.sites)}
        missed = [
            site for site in unreached(self.sites, self.found) if site not in exempt
        ]
        self.assertEqual(
            [str(site) for site in missed],
            [],
            "sites that no case reaches: add a case to testdata/cases that "
            "reaches each, or exempt it in _EXEMPT with why no input does",
        )

    def test_each_exemption_names_one_site_that_no_case_reaches(self) -> None:
        for key, why in _EXEMPT.items():
            with self.subTest(key=key):
                (site,) = key.find(self.sites)
                self.assertEqual(
                    unreached([site], self.found),
                    [site],
                    f"{site} is reached, but exempt: {why}",
                )

    def test_each_form_of_a_sites_words_is_reached_but_the_exempt(self) -> None:
        for key, forms in _VARIANTS.items():
            self.assertEqual(len(key.find(self.sites)), 1, f"{key} names one site")
            for form, pattern in forms.items():
                with self.subTest(key=key, form=form):
                    matched = [
                        problem
                        for problem in self.found.problems
                        if re.fullmatch(pattern, problem, re.DOTALL)
                    ]
                    why = _EXEMPT_VARIANTS.get((key, form))
                    if why is None:
                        self.assertTrue(
                            matched,
                            f"no case gives {form!r} of {key}: add one, or exempt "
                            "it in _EXEMPT_VARIANTS with why no input does",
                        )
                    else:
                        self.assertEqual(matched, [], f"given, but exempt: {why}")
        for key, form in _EXEMPT_VARIANTS:
            with self.subTest(exempt=(key, form)):
                self.assertIn(form, _VARIANTS.get(key, {}))


_TOY = """
def check(problems):
    problems.append("a")
    if problems:
        problems.extend(
            ["b", "c"]
        )
    other.append("d")
    problems[0].append("e")

    def inner(found):
        found += ["f"]
        raise ValueError("g")

def done(found):
    found.append("h")
"""


class SitesTest(unittest.TestCase):
    def test_the_sites_are_appends_extends_and_raises(self) -> None:
        self.assertEqual(
            [(s.function, s.first, s.last, s.text) for s in sites("toy.py", _TOY)],
            [
                ("check", 3, 3, "problems.append('a')"),
                ("check", 5, 7, "problems.extend(['b', 'c'])"),
                ("check.inner", 12, 12, "found += ['f']"),
                ("check.inner", 13, 13, "raise ValueError('g')"),
                ("done", 16, 16, "found.append('h')"),
            ],
        )

    def test_a_site_is_reached_by_any_of_its_lines(self) -> None:
        extend, append = (
            Site("toy.py", "check", 5, 7, "problems.extend"),
            Site("toy.py", "done", 16, 16, "found.append"),
        )
        found = Reached(frozenset({("toy.py", 6)}), ())
        self.assertEqual(unreached([extend, append], found), [append])

    def test_the_traced_lines_are_the_sources_alone(self) -> None:
        package = circuit_pb2.Package(
            modules=[circuit_pb2.Module(name="_cell")], top="gone"
        )
        found = reached([package])
        self.assertIn("top module 'gone' is not defined", found.problems)
        self.assertEqual({file for file, _ in found.lines}, {"validate.py"})
        # The site of the top's problem is reached, the floating gates' not,
        # as validation finds problems first.
        (top,) = [site for site in _sources() if "is not defined" in site.text]
        self.assertEqual(unreached([top], found), [])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--package", action="append", default=[])
    arguments, rest = parser.parse_known_args()
    PACKAGES.extend(arguments.package)
    unittest.main(argv=sys.argv[:1] + rest)
