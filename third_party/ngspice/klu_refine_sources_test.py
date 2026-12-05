# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Static source guard over patched ngspice sources for klu_refine.patch (v6).

Verifies directly against the patched `@ngspice` source tree that:

1. Every device type allowed by `klu_refine_is_allowed_dev` in
   `src/maths/ni/niklurefine.c` is accounted for in this test's device map, and
   `CKTkluRefineCheckScope` fails closed under `#ifdef USE_OMP`.
2. In every in-scope device directory, the text that a DC load can reach
   names no matrix pointer field (`...Ptr`), binding field (`...Binding`),
   circuit matrix or sparse-matrix call outside the compensated
   `KLU_REFINE_ADD` / `KLU_REFINE_SUB` / `KLU_REFINE_BRANCH` /
   `KLU_REFINE_QUAD` calls. That text is every `.c` file of the directory,
   less code compiled only under `USE_OMP` and less the bodies of the functions
   that the device's `*init.c` registers in another slot than `.DEVload`.
3. In `src/include/ngspice/cktdefs.h`, `KLU_REFINE_ADD` and `KLU_REFINE_SUB`
   route active loads through the out-of-line function `CKTkluRefineAddEntry`
   in `niklurefine.c` (where FP contraction is disabled) and execute the raw
   stock statement when inactive.

An ngspice upgrade that adds a write to an in-scope DC loader, or a device
type to the scope list without converting its loader, fails this test when the
write names one of those things. It reads text, not the program: it cannot see
a pointer that reaches a loader some other way, and it trusts each `*init.c`
for which functions are not DC loaders.
"""

from __future__ import annotations

import os
import re
import unittest
from pathlib import Path

from python.runfiles import Runfiles

# Map from get_<key>_info() in niklurefine.c to device subdirectory under
# src/spicelib/devices/.
_DEV_INFO_TO_DIR: dict[str, str] = {
    "asrc": "asrc",
    "bsim4v5": "bsim4v5",
    "bsim4v6": "bsim4v6",
    "cap": "cap",
    "cccs": "cccs",
    "ccvs": "ccvs",
    "dio": "dio",
    "ind": "ind",
    "mut": "ind",
    "isrc": "isrc",
    "res": "res",
    "vccs": "vccs",
    "vcvs": "vcvs",
    "vsrc": "vsrc",
}

# The four macros through which a DC loader may reach the matrix.
_MACRO_CALL_RE = re.compile(r"\bKLU_REFINE_(ADD|SUB|BRANCH|QUAD)\s*\(")

# Anything else that can reach a matrix entry from device code: a matrix pointer
# field (`...Ptr`, indexed or not), a KLU binding field (`...Binding`, whose
# `CSC` member is the same pointer), the circuit's matrix, or a sparse-matrix
# call. Outside the four macros, a DC-reachable function may name none of them,
# whatever it then does with it (dereference, index, increment, alias, pass on).
# A field's name counts wherever it stands, also bare, as a local macro that
# builds `here->f` from its argument would be given it. The accessors of an
# instance's model (`RESmodPtr`, `GENmodPtr`) are no matrix pointers.
_MATRIX_ACCESS_RE = re.compile(
    r"\b(?![A-Za-z_]\w*modPtr\b)[A-Za-z_]\w*(?:Ptr|Binding)\b"
    r"|(?:->|\.)\s*[A-Za-z_]\w*(?:Ptr|ptr|Binding)\w*"
    r"|\bCKTmatrix\b"
    r"|\bSMP[A-Za-z]\w*\s*\("
)


def _source_files() -> dict[str, Path]:
    """Return a map from ngspice-relative path (src/...) to runfile Path."""
    rf = Runfiles.Create()
    assert rf is not None
    raw = os.environ.get("KLU_REFINE_SOURCES", "")
    assert raw, "KLU_REFINE_SOURCES environment variable is unset"
    out: dict[str, Path] = {}
    for rloc in raw.split():
        resolved = rf.Rlocation(rloc)
        assert resolved is not None, f"Could not resolve runfile {rloc}"
        p = Path(resolved)
        assert p.is_file(), f"Missing runfile {p}"
        idx = rloc.find("src/")
        assert idx >= 0, f"Unexpected source path {rloc}"
        out[rloc[idx:]] = p
    return out


def _strip_c_comments(text: str) -> str:
    """Replace C /* ... */ and // ... comments with spaces, preserving newlines."""

    def _blank(m: re.Match[str]) -> str:
        s = m.group(0)
        return "".join("\n" if ch == "\n" else " " for ch in s)

    return re.sub(r"/\*.*?\*/|//[^\n]*", _blank, text, flags=re.S)


_DEFINED_RE = re.compile(r"defined\s*(?:\(\s*(\w+)\s*\)|(\w+))")


def _condition_value(expr: str) -> bool | None:
    """Evaluate a preprocessor condition for the build that the correction runs in.

    That build defines KLU and does not define USE_OMP. Returns True or False
    when the condition has that value whatever else is defined, and None when
    it depends on another macro or is not a plain `defined` expression.
    """
    unknown: list[str] = []

    def _sub(m: re.Match[str]) -> str:
        name = m.group(1) or m.group(2)
        if name == "KLU":
            return " True "
        if name == "USE_OMP":
            return " False "
        if name not in unknown:
            unknown.append(name)
        return f" u{unknown.index(name)} "

    py = _DEFINED_RE.sub(_sub, expr)
    py = py.replace("&&", " and ").replace("||", " or ")
    py = re.sub(r"!(?!=)", " not ", py)
    if (
        not re.fullmatch(r"(?:\s|True|False|u\d+|and|or|not|\(|\))+", py)
        or len(unknown) > 6
    ):
        return None
    values: set[bool] = set()
    for bits in range(1 << len(unknown)):
        env = {f"u{i}": bool(bits >> i & 1) for i in range(len(unknown))}
        try:
            values.add(bool(eval(py, {"__builtins__": {}}, env)))  # noqa: S307
        except SyntaxError:
            return None
    return values.pop() if len(values) == 1 else None


def _strip_omp_only_blocks(text: str) -> str:
    """Blank the lines that this build does not compile (preserving line numbers).

    The build defines KLU and not USE_OMP. A branch is blanked only when its
    condition is false, or an earlier branch of its conditional is true,
    whatever else is defined: `#ifdef USE_OMP`, `#if !defined(KLU) ||
    defined(USE_OMP)` and the `#else` of `#if defined(KLU) &&
    !defined(USE_OMP)` go, while `#if defined(USE_OMP) || defined(KLU)` and
    anything that depends on another macro stay and are scanned.
    """
    out: list[str] = []
    # One frame per open conditional: [an earlier branch is always taken, skip this branch].
    stack: list[list[bool]] = []
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("#"):
            m_ifdef = re.match(r"^#\s*ifdef\s+(\w+)", s)
            m_ifndef = re.match(r"^#\s*ifndef\s+(\w+)", s)
            m_if = re.match(r"^#\s*if\b(.*)", s)
            m_elif = re.match(r"^#\s*elif\b(.*)", s)
            if m_ifdef or m_ifndef or m_if:
                if m_ifdef:
                    value = _condition_value(f"defined({m_ifdef.group(1)})")
                elif m_ifndef:
                    value = _condition_value(f"!defined({m_ifndef.group(1)})")
                else:
                    assert m_if is not None
                    value = _condition_value(m_if.group(1))
                stack.append([value is True, value is False])
            elif m_elif:
                assert stack, f"Unmatched #elif: {line}"
                value = _condition_value(m_elif.group(1))
                taken = stack[-1][0]
                stack[-1] = [taken or value is True, taken or value is False]
            elif re.match(r"^#\s*else\b", s):
                assert stack, f"Unmatched #else: {line}"
                stack[-1] = [True, stack[-1][0]]
            elif re.match(r"^#\s*endif\b", s):
                assert stack, f"Unmatched #endif: {line}"
                stack.pop()
            out.append(line)
            continue

        out.append("" if any(skip for _, skip in stack) else line)
    assert not stack, f"Unclosed preprocessor conditionals: {stack}"
    return "\n".join(out)


def _extract_c_function(text: str, func_name: str) -> tuple[int, str]:
    """Return (1-based start line, body text) of top-level C function `func_name`."""
    # Match function definition at column 0 (ngspice style: `int\nFUNC(...)` or `int FUNC(...)`).
    pat = re.compile(
        rf"^(?:[A-Za-z_][\w\s\*]*\s+)?{re.escape(func_name)}\s*\([^;{{}}]*\)\s*(?:/\*.*?\*/\s*)?\{{",
        re.M | re.S,
    )
    m = pat.search(text)
    assert m is not None, f"Function definition for {func_name} not found"
    start_line = text.count("\n", 0, m.start()) + 1
    brace_pos = m.end() - 1
    depth = 0
    i = brace_pos
    while i < len(text):
        ch = text[i]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return start_line, text[m.start() : i + 1]
        i += 1
    raise AssertionError(f"Unclosed brace in function {func_name}")


def _blank(text: str, start: int, end: int) -> str:
    """Replace text[start:end] with spaces, preserving newlines."""
    return (
        text[:start]
        + "".join("\n" if ch == "\n" else " " for ch in text[start:end])
        + text[end:]
    )


# The macros of `cktdefs.h`, pinned: every converted write depends on them, so a
# change to them is a change to review, and this text changes with it.
_MACROS = r"""#if defined(KLU) && !defined(USE_OMP)
#define KLU_REFINE_ADD(ckt, ptr, val) \
    do { \
        if ((ckt)->CKTkluRefineActive) { \
            double *_klu_p = (ptr); \
            double _klu_v = (val); \
            if (!CKTkluRefineAddEntry((ckt), _klu_p, _klu_v)) \
                *(_klu_p) += _klu_v; \
        } else { \
            *(ptr) += (val); \
        } \
    } while (0)
#define KLU_REFINE_SUB(ckt, ptr, val) \
    do { \
        if ((ckt)->CKTkluRefineActive) { \
            double *_klu_p = (ptr); \
            double _klu_v = (val); \
            if (!CKTkluRefineAddEntry((ckt), _klu_p, -(_klu_v))) \
                *(_klu_p) -= _klu_v; \
        } else { \
            *(ptr) -= (val); \
        } \
    } while (0)
#define KLU_REFINE_BRANCH(ckt, n1, n2, g, p11, p22, p12, p21) \
    do { \
        if (!(ckt)->CKTkluRefineActive || \
            !CKTkluRefineDeferBranch((ckt), (n1), (n2), (g), \
                                     (p11), (p22), (p12), (p21))) { \
            *(p11) += (g); \
            *(p22) += (g); \
            *(p12) -= (g); \
            *(p21) -= (g); \
        } \
    } while (0)
#define KLU_REFINE_QUAD(ckt, pos, neg, cpos, cneg, g, pp, nn, pn, np) \
    do { \
        if (!(ckt)->CKTkluRefineActive || \
            !CKTkluRefineDeferQuad((ckt), (pos), (neg), (cpos), (cneg), (g), \
                                   (pp), (nn), (pn), (np))) { \
            *(pp) += (g); \
            *(pn) -= (g); \
            *(np) -= (g); \
            *(nn) += (g); \
        } \
    } while (0)
#else
#define KLU_REFINE_ADD(ckt, ptr, val) (*(ptr) += (val))
#define KLU_REFINE_SUB(ckt, ptr, val) (*(ptr) -= (val))
#define KLU_REFINE_BRANCH(ckt, n1, n2, g, p11, p22, p12, p21) \
    do { \
        *(p11) += (g); \
        *(p22) += (g); \
        *(p12) -= (g); \
        *(p21) -= (g); \
    } while (0)
#define KLU_REFINE_QUAD(ckt, pos, neg, cpos, cneg, g, pp, nn, pn, np) \
    do { \
        *(pp) += (g); \
        *(pn) -= (g); \
        *(np) -= (g); \
        *(nn) += (g); \
    } while (0)
#endif
"""


# Which arguments of each macro are matrix pointers.
_POINTER_ARGS: dict[str, tuple[int, ...]] = {
    "ADD": (1,),
    "SUB": (1,),
    "BRANCH": (4, 5, 6, 7),
    "QUAD": (6, 7, 8, 9),
}
_ARG_COUNT = {"ADD": 3, "SUB": 3, "BRANCH": 8, "QUAD": 10}

# A pointer argument names one pointer field of an instance and nothing else,
# optionally indexed by a plain counter as ASRC's pointer array is.
_POINTER_ARG_RE = re.compile(
    r"\s*[A-Za-z_]\w*\s*->\s*[A-Za-z_]\w*Ptr\w*(?:\s*\[\s*[A-Za-z_]\w*(?:\+\+)?\s*\])?\s*"
)


def _blank_macro_calls(text: str, rel: str, violations: list[str]) -> str:
    """Blank the name and the pointer arguments of every KLU_REFINE_* call.

    The other arguments, the value above all, stay in the text and are scanned
    with the rest, so a write tucked into a value expression is still seen. A
    pointer argument that is more than a plain pointer field is a violation.
    """
    pos = 0
    while True:
        m = _MACRO_CALL_RE.search(text, pos)
        if m is None:
            return text
        kind = m.group(1)
        lineno = text.count("\n", 0, m.start()) + 1
        depth = 0
        i = m.end() - 1
        arg_start = m.end()
        spans: list[tuple[int, int]] = []
        while i < len(text):
            ch = text[i]
            if ch in "([":
                depth += 1
            elif ch in ")]":
                depth -= 1
                if depth == 0:
                    spans.append((arg_start, i))
                    break
            elif ch == "," and depth == 1:
                spans.append((arg_start, i))
                arg_start = i + 1
            i += 1
        assert depth == 0, f"{rel}:{lineno}: unclosed KLU_REFINE_{kind} call"
        if len(spans) != _ARG_COUNT[kind]:
            violations.append(
                f"{rel}:{lineno}: KLU_REFINE_{kind} with {len(spans)} arguments"
            )
        text = _blank(text, m.start(), m.end() - 1)
        for index in _POINTER_ARGS[kind]:
            if index >= len(spans):
                continue
            a, b = spans[index]
            if _POINTER_ARG_RE.fullmatch(text[a:b]) is None:
                violations.append(
                    f"{rel}:{lineno}: KLU_REFINE_{kind} pointer argument "
                    f"`{' '.join(text[a:b].split())}`"
                )
            text = _blank(text, a, b)
        pos = i + 1


def _registered_functions(init_text: str) -> list[tuple[str, str]]:
    """Return (slot, function) for every non-NULL `.DEVslot = function` of an `*init.c`.

    The function is the last identifier of the initializer, which may carry a
    cast, as `asrcinit.c`'s `.DEVsetup = (int (*)(SMPmatrix *, ...)) ASRCsetup`.
    """
    out: list[tuple[str, str]] = []
    for m in re.finditer(r"\.(DEV\w+)\s*=", init_text):
        depth = 0
        end = m.end()
        while end < len(init_text):
            ch = init_text[end]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif (ch == "," and depth == 0) or ch in "};":
                break
            end += 1
        names = re.findall(r"[A-Za-z_]\w*", init_text[m.end() : end])
        assert names, f"No initializer for .{m.group(1)}"
        if names[-1] != "NULL":
            out.append((m.group(1), names[-1]))
    return out


def _top_level_functions(text: str) -> set[str]:
    """Return the names of the functions defined at file scope in `text`."""
    text = re.sub(r"\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])+'", '""', text)
    names: set[str] = set()
    depth = 0
    for i, ch in enumerate(text):
        if ch == "{":
            if depth == 0:
                m = re.search(
                    r"([A-Za-z_]\w*)\s*\((?:[^;{}()]|\([^;{}()]*\))*\)\s*$",
                    text[max(0, i - 2000) : i],
                    re.S,
                )
                if m is not None and m.group(1) not in ("if", "for", "while", "switch"):
                    names.add(m.group(1))
            depth += 1
        elif ch == "}":
            depth -= 1
    return names


def _scan_in_scope_dirs(
    sources: dict[str, str], dirs: list[str] | None = None
) -> tuple[list[str], set[str]]:
    """Return (violations, DEVload functions checked) for the given device directories.

    In each directory every `.c` file is scanned whole, less code compiled only
    under USE_OMP and less the bodies of the functions that the device's
    `*init.c` registers in a slot other than `.DEVload` (AC, pole-zero, noise,
    sensitivity, setup, binding and the like), found by name and not by file
    name; a file that defines only such functions is skipped whole. A function registered both as `.DEVload` and in another slot, as the
    linear controlled sources' loaders are, is scanned. What is left, helper
    functions and file-scope macros included, may reach the matrix only through
    the four KLU_REFINE_* macros.
    """
    violations: list[str] = []
    checked: set[str] = set()
    for dev_dir in sorted(set(_DEV_INFO_TO_DIR.values())) if dirs is None else dirs:
        prefix = f"src/spicelib/devices/{dev_dir}/"
        dir_files = sorted(
            rel for rel in sources if rel.startswith(prefix) and rel.endswith(".c")
        )
        dc_funcs: set[str] = set()
        other_funcs: set[str] = set()
        init_files = [rel for rel in dir_files if rel.endswith("init.c")]
        assert init_files, f"No *init.c found for {dev_dir}"
        for rel in init_files:
            for slot, fn in _registered_functions(_strip_c_comments(sources[rel])):
                (dc_funcs if slot == "DEVload" else other_funcs).add(fn)
        assert dc_funcs or dev_dir == "ind", f"No .DEVload entry found for {dev_dir}"
        other_funcs -= dc_funcs
        found_dc: set[str] = set()
        for rel in dir_files:
            cleaned = _strip_omp_only_blocks(_strip_c_comments(sources[rel]))
            defined = _top_level_functions(cleaned)
            if defined and defined <= other_funcs:
                # Only AC, pole-zero, setup and the like: nothing here, file-scope
                # macros included, is reachable from a DC load.
                continue
            for fn in sorted(dc_funcs):
                try:
                    _extract_c_function(cleaned, fn)
                except AssertionError:
                    continue
                found_dc.add(fn)
                checked.add(f"{rel}:{fn}")
            for fn in sorted(other_funcs):
                try:
                    start_line, body = _extract_c_function(cleaned, fn)
                except AssertionError:
                    continue
                offset = cleaned.index(body)
                assert cleaned.count("\n", 0, offset) + 1 == start_line
                cleaned = _blank(cleaned, offset, offset + len(body))
            cleaned = _blank_macro_calls(cleaned, rel, violations)
            for m in _MATRIX_ACCESS_RE.finditer(cleaned):
                lineno = cleaned.count("\n", 0, m.start()) + 1
                violations.append(f"{rel}:{lineno}: {m.group(0).strip()}")
            # A DC-reachable function must not call one that was left out.
            if other_funcs:
                calls = re.compile(
                    r"\b("
                    + "|".join(re.escape(fn) for fn in sorted(other_funcs))
                    + r")\s*\("
                )
                for m in calls.finditer(cleaned):
                    lineno = cleaned.count("\n", 0, m.start()) + 1
                    violations.append(
                        f"{rel}:{lineno}: call of non-DC function {m.group(1)}"
                    )
        missing = dc_funcs - found_dc
        assert not missing, (
            f"Could not locate definition of {sorted(missing)} in {dev_dir}/"
        )
    return violations, checked


class KluRefineSourcesGuardTest(unittest.TestCase):
    def test_scope_allowlist_and_use_omp_fail_closed(self) -> None:
        files = _source_files()
        niklu = files["src/maths/ni/niklurefine.c"].read_text()

        # Extract klu_refine_is_allowed_dev body and verify exact 14-device match.
        _, allow_body = _extract_c_function(niklu, "klu_refine_is_allowed_dev")
        found_keys = re.findall(r"get_([a-z0-9_]+)_info\s*\(\s*\)", allow_body)
        self.assertEqual(
            set(found_keys),
            set(_DEV_INFO_TO_DIR.keys()),
            f"niklurefine.c allowlist drifted from audited devices: {found_keys}",
        )

        # Verify CKTkluRefineCheckScope fails closed if USE_OMP is ever defined.
        _, scope_body = _extract_c_function(niklu, "CKTkluRefineCheckScope")
        self.assertRegex(
            scope_body,
            r"#ifdef\s+USE_OMP\b[\s\S]*?CKTkluRefineScopeOk\s*=\s*0;",
            "CKTkluRefineCheckScope must fail closed when USE_OMP is defined",
        )

        # Verify KLU_REFINE_ADD / KLU_REFINE_SUB use CKTkluRefineAddEntry under
        # defined(KLU) && !defined(USE_OMP) and raw stock statements otherwise.
        cktdefs = files["src/include/ngspice/cktdefs.h"].read_text()
        self.assertIn("extern int CKTkluRefineAddEntry(", cktdefs)

        def squeeze(text: str) -> str:
            return " ".join(text.replace("\\\n", " ").split())

        self.assertIn(
            squeeze(_MACROS),
            squeeze(cktdefs),
            "cktdefs.h's KLU_REFINE_* macros differ from the pinned text",
        )
        self.assertEqual(
            len(
                re.findall(
                    r"#\s*define\s+KLU_REFINE_(?:ADD|SUB|BRANCH|QUAD)\b", cktdefs
                )
            ),
            8,
            "cktdefs.h defines a KLU_REFINE_* macro outside the pinned block",
        )

    def test_no_raw_matrix_writes_in_any_in_scope_dc_loader(self) -> None:
        files = _source_files()
        violations, checked = _scan_in_scope_dirs(
            {rel: p.read_text() for rel, p in files.items()}
        )
        self.assertEqual(
            violations,
            [],
            "Matrix access outside the KLU_REFINE_* macros in in-scope DC loader paths:\n"
            + "\n".join(violations),
        )
        # 14 types minus mutual, whose DEVload is NULL.
        self.assertEqual(len(checked), 13, sorted(checked))

    def test_guard_catches_synthetic_raw_writes(self) -> None:
        init = """SPICEdev FOOinfo = {
    .DEVload = FOOload,
    .DEVacLoad = FOOacLoad,
    .DEVsetup = FOOsetup,
};
"""
        clean = """int
FOOload(GENmodel *inModel, CKTcircuit *ckt)
{
#ifdef USE_OMP
    *(here->FOOposPtr) += 1.0;
#else
    KLU_REFINE_ADD(ckt, here->FOOposPtr, m * (a + b));
    KLU_REFINE_SUB(ckt,
                   here->FOOnegPtr[j++], f(x, (y)));
#endif
    *(ckt->CKTrhs + here->FOOposNode) += i;
    model = FOOmodPtr(here);
    return OK;
}
int
FOOacLoad(GENmodel *inModel, CKTcircuit *ckt)
{
    *(here->FOOposPtr) += 1.0;
    return OK;
}
int
FOOsetup(SMPmatrix *matrix, GENmodel *inModel, CKTcircuit *ckt, int *states)
{
    here->FOOposPtr = SMPmakeElt(matrix, here->FOOposNode, here->FOOposNode);
    return OK;
}
"""

        def scan(load_c: str) -> list[str]:
            found, checked = _scan_in_scope_dirs(
                {
                    "src/spicelib/devices/foo/fooinit.c": init,
                    "src/spicelib/devices/foo/fooload.c": load_c,
                },
                dirs=["foo"],
            )
            self.assertEqual(len(checked), 1, checked)
            return found

        self.assertEqual(scan(clean), [])
        marker = "    return OK;\n}\nint\nFOOacLoad"
        self.assertIn(marker, clean)
        in_load = [
            "    *(here->FOOposPtr) += g;\n",
            "    *here->FOOposPtr\n -= g;\n",
            "    here->FOOposPtr[0] += g;\n",
            "    *here->FOOposPtr[0] += 1.0;\n",
            "    (*(here->FOOposPtr))++;\n",
            "    q = inst->FOOposPtr; *q += g;\n",
            "    stamp(here->FOOposPtr, g);\n",
            "    *(here->FOOposBinding->CSC) += g;\n",
            "    SMPaddElt(ckt->CKTmatrix, 1, 1, g);\n",
        ]
        for line in in_load:
            with self.subTest(line=line.strip()):
                self.assertNotEqual(scan(clean.replace(marker, line + marker)), [])
        # A raw write that this build compiles although its condition names USE_OMP.
        klu_or_omp = "#if defined(USE_OMP) || defined(KLU)\n    *(here->FOOposPtr) += g;\n#endif\n"
        self.assertNotEqual(scan(clean.replace(marker, klu_or_omp + marker)), [])
        # One that only a build without KLU, or with USE_OMP, compiles is left out.
        not_this_build = "#if !defined(KLU) || defined(USE_OMP)\n    *(here->FOOposPtr) += g;\n#endif\n"
        self.assertEqual(scan(clean.replace(marker, not_this_build + marker)), [])
        # A write inside a macro call's value, and a pointer argument that is
        # more than a field.
        in_value = (
            "    KLU_REFINE_ADD(ckt, here->FOOposPtr, (*(here->FOOnegPtr) += g, g));\n"
        )
        self.assertNotEqual(scan(clean.replace(marker, in_value + marker)), [])
        in_pointer = (
            "    KLU_REFINE_ADD(ckt, (*(here->FOOnegPtr) += g, here->FOOposPtr), g);\n"
        )
        self.assertNotEqual(scan(clean.replace(marker, in_pointer + marker)), [])
        # A local macro that builds the field from a bare name.
        by_name = "#define STAMP(f, v) (*(here->f) += (v))\n"
        self.assertNotEqual(
            scan(
                by_name + clean.replace(marker, "    STAMP(FOOposPtr, 1.0);\n" + marker)
            ),
            [],
        )
        # A DC loader that calls a function registered in another slot.
        calls_ac = "    FOOacLoad(inModel, ckt);\n"
        self.assertNotEqual(scan(clean.replace(marker, calls_ac + marker)), [])
        helper = "static void foo_helper(FOOinstance *here, double g)\n{ *(here->FOOposPtr) += g; }\n"
        self.assertNotEqual(scan(helper + clean), [])
        other_file, checked = _scan_in_scope_dirs(
            {
                "src/spicelib/devices/foo/fooinit.c": init,
                "src/spicelib/devices/foo/fooload.c": clean,
                "src/spicelib/devices/foo/foohelp.c": helper,
            },
            dirs=["foo"],
        )
        self.assertNotEqual(other_file, [])
        # A function registered both as the DC and as the AC loader is still scanned.
        both = init.replace(".DEVacLoad = FOOacLoad", ".DEVacLoad = FOOload")
        found, _ = _scan_in_scope_dirs(
            {
                "src/spicelib/devices/foo/fooinit.c": both,
                "src/spicelib/devices/foo/fooload.c": clean.replace(
                    marker, in_load[0] + marker
                ),
            },
            dirs=["foo"],
        )
        self.assertTrue(
            any("FOOposPtr" in v and "fooload.c" in v for v in found), found
        )


if __name__ == "__main__":
    unittest.main()
