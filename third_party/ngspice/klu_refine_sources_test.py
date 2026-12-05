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
_MACRO_CALL_RE = re.compile(r"\bKLU_REFINE_(?:ADD|SUB|BRANCH|QUAD)\s*\(")

# Anything else that can reach a matrix entry from device code: a matrix pointer
# field (`...Ptr`, indexed or not), a KLU binding field (`...Binding`, whose
# `CSC` member is the same pointer), the circuit's matrix, or a sparse-matrix
# call. Outside the four macros, a DC-reachable function may name none of them,
# whatever it then does with it (dereference, index, increment, alias, pass on).
_MATRIX_ACCESS_RE = re.compile(
    r"(?:->|\.)\s*[A-Za-z_]\w*(?:Ptr|ptr|Binding)\w*"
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


def _strip_omp_only_blocks(text: str) -> str:
    """Blank out lines compiled only when USE_OMP is defined (preserving line numbers).

    Tracks nested preprocessor conditionals (`#ifdef`, `#ifndef`, `#if`,
    `#elif`, `#else`, `#endif`). When an `#ifdef USE_OMP` (or `#if ...
    defined(USE_OMP)` without `!defined(USE_OMP)`) branch is active, its lines
    are replaced with empty lines; its `#else` branch is kept.
    """
    out: list[str] = []
    # Stack entries: (is_omp_cond, currently_skipping)
    stack: list[tuple[bool, bool]] = []
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("#"):
            m_ifdef = re.match(r"^#\s*ifdef\s+(\w+)", s)
            m_ifndef = re.match(r"^#\s*ifndef\s+(\w+)", s)
            m_if = re.match(r"^#\s*if\b(.*)", s)
            m_else = re.match(r"^#\s*else\b", s)
            m_elif = re.match(r"^#\s*elif\b(.*)", s)
            m_endif = re.match(r"^#\s*endif\b", s)
            if m_ifdef:
                is_omp = m_ifdef.group(1) == "USE_OMP"
                stack.append((is_omp, is_omp))
            elif m_ifndef:
                is_omp = m_ifndef.group(1) == "USE_OMP"
                stack.append((is_omp, False))
            elif m_if:
                expr = m_if.group(1)
                is_omp_only = "USE_OMP" in expr and "!defined(USE_OMP)" not in expr
                stack.append((is_omp_only, is_omp_only))
            elif m_elif:
                assert stack, f"Unmatched #elif: {line}"
                expr = m_elif.group(1)
                is_omp_only = "USE_OMP" in expr and "!defined(USE_OMP)" not in expr
                stack[-1] = (is_omp_only, is_omp_only)
            elif m_else:
                assert stack, f"Unmatched #else: {line}"
                is_omp, skipping = stack[-1]
                stack[-1] = (is_omp, (not skipping) if is_omp else False)
            elif m_endif:
                assert stack, f"Unmatched #endif: {line}"
                stack.pop()
            out.append(line)
            continue

        if any(skipping for _, skipping in stack):
            out.append("")
        else:
            out.append(line)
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


def _blank_macro_calls(text: str) -> str:
    """Blank every KLU_REFINE_ADD/SUB/BRANCH/QUAD call, arguments included."""
    pos = 0
    while True:
        m = _MACRO_CALL_RE.search(text, pos)
        if m is None:
            return text
        depth = 0
        i = m.end() - 1
        while i < len(text):
            if text[i] == "(":
                depth += 1
            elif text[i] == ")":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        assert depth == 0, f"Unclosed macro call at offset {m.start()}"
        text = _blank(text, m.start(), i + 1)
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
            cleaned = _blank_macro_calls(cleaned)
            for m in _MATRIX_ACCESS_RE.finditer(cleaned):
                lineno = cleaned.count("\n", 0, m.start()) + 1
                violations.append(f"{rel}:{lineno}: {m.group(0).strip()}")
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
        self.assertIn("#if defined(KLU) && !defined(USE_OMP)", cktdefs)
        self.assertIn("#define KLU_REFINE_ADD(", cktdefs)
        self.assertIn("#define KLU_REFINE_SUB(", cktdefs)
        self.assertIn("#define KLU_REFINE_BRANCH(", cktdefs)
        self.assertIn("#define KLU_REFINE_QUAD(", cktdefs)
        self.assertIn("CKTkluRefineAddEntry(", cktdefs)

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
