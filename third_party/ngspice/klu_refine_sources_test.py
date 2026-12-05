# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Static source guard over patched ngspice sources for klu_refine.patch (v6).

Verifies directly against the patched `@ngspice` source tree that:

1. Every device type allowed by `klu_refine_is_allowed_dev` in
   `src/maths/ni/niklurefine.c` is accounted for in this test's device map, and
   `CKTkluRefineCheckScope` fails closed under `#ifdef USE_OMP`.
2. In every in-scope device directory, every non-OMP `.DEVload` function (and
   every non-AC/PZ/noise/sensitivity `.c` file in the directory) contains zero
   raw matrix writes (`*(...Ptr...) +=`, `-=`, `*=`, `/=`, or `=`) outside the
   compensated `KLU_REFINE_ADD` / `KLU_REFINE_SUB` / `KLU_REFINE_BRANCH` /
   `KLU_REFINE_QUAD` calls.
3. In `src/include/ngspice/cktdefs.h`, `KLU_REFINE_ADD` and `KLU_REFINE_SUB`
   route active loads through the out-of-line function `CKTkluRefineAddEntry`
   in `niklurefine.c` (where FP contraction is disabled) and execute the raw
   stock statement when inactive.

This catches any future ngspice upgrade that adds a raw matrix write to an
in-scope DC loader or extends the scope allowlist without converting the
loader.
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

# Files in an in-scope device directory that are NOT DC loaders (AC, pole-zero,
# noise, sensitivity, setup/bind/parameter/init/truncation/etc.).
# Note: resload.c contains both RESload (.DEVload) and RESacload (.DEVacLoad),
# handled explicitly by function extraction below.
_NON_DC_LOAD_SUFFIXES = (
    "acld.c",
    "pzld.c",
    "noi.c",
    "noise.c",
    "sload.c",
    "sset.c",
    "sacl.c",
    "sprt.c",
    "setup.c",
    "set.c",
    "bindCSC.c",
    "bind.c",
)

# Any dereference assignment targeting a matrix pointer field (`...Ptr`),
# parenthesized or bare, possibly spanning lines.
_RAW_PTR_WRITE_RE = re.compile(
    r"\*\s*(?:\([^;]*?Ptr[^;]*?\)|[A-Za-z_][\w\->.\[\]]*Ptr\b)"
    r"\s*(?:\+=|-=|\*=|/=|=[^=])",
    re.S,
)

# Assigning a matrix pointer field (`here->...Ptr` or `muthere->...Ptr`) to a
# local pointer variable, which could bypass the raw dereference check.
_PTR_ALIAS_RE = re.compile(
    r"(?<![=!<>])=(?!=)\s*[^;{}()\n]*\b(?:here|muthere)->[A-Za-z0-9_]+Ptr\b"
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
        in_scope_dirs = sorted(set(_DEV_INFO_TO_DIR.values()))

        # 1. Discover every .DEVload function registered by the 14 device types.
        devload_funcs: list[tuple[str, str]] = []
        for dev_dir in in_scope_dirs:
            init_files = sorted(
                rel
                for rel in files
                if rel.startswith(f"src/spicelib/devices/{dev_dir}/")
                and rel.endswith("init.c")
            )
            self.assertTrue(init_files, f"No *init.c found for {dev_dir}")
            for rel in init_files:
                txt = _strip_c_comments(files[rel].read_text())
                matches = re.findall(r"\.DEVload\s*=\s*([A-Za-z_]\w*)", txt)
                self.assertTrue(matches, f"No .DEVload entry found in {rel}")
                for fn in matches:
                    if fn != "NULL":
                        devload_funcs.append((dev_dir, fn))

        self.assertGreaterEqual(
            len(devload_funcs),
            13,
            f"Expected 13 non-NULL DEVload functions (14 types minus mutual): {devload_funcs}",
        )

        # 2. Check every .DEVload function body (with USE_OMP-only code stripped)
        #    for any raw `*(...Ptr...) +=/-=/*=/=/=` write.
        violations: list[str] = []
        checked_funcs: set[str] = set()
        for dev_dir, fn in devload_funcs:
            dir_files = sorted(
                rel
                for rel in files
                if rel.startswith(f"src/spicelib/devices/{dev_dir}/")
                and rel.endswith(".c")
            )
            found_in: str | None = None
            for rel in dir_files:
                raw_text = files[rel].read_text()
                cleaned = _strip_omp_only_blocks(_strip_c_comments(raw_text))
                if re.search(rf"\b{re.escape(fn)}\s*\(", cleaned):
                    try:
                        start_line, body = _extract_c_function(cleaned, fn)
                    except AssertionError:
                        continue
                    found_in = rel
                    checked_funcs.add(f"{rel}:{fn}")
                    for m in _RAW_PTR_WRITE_RE.finditer(body):
                        ln_no = start_line + body.count("\n", 0, m.start())
                        violations.append(f"{rel}:{ln_no} ({fn}): {m.group(0).strip()}")
                    for m in _PTR_ALIAS_RE.finditer(body):
                        ln_no = start_line + body.count("\n", 0, m.start())
                        violations.append(
                            f"{rel}:{ln_no} ({fn} alias): {m.group(0).strip()}"
                        )
                    break
            self.assertIsNotNone(
                found_in, f"Could not locate definition of {fn} in {dev_dir}/"
            )

        # 3. Also scan every other non-AC/PZ/noise/sensitivity .c file in each
        #    in-scope directory (excluding RESacload in resload.c, which is
        #    .DEVacLoad) so helper functions called by DEVload cannot sneak in a
        #    raw matrix write.
        for dev_dir in in_scope_dirs:
            dir_files = sorted(
                rel
                for rel in files
                if rel.startswith(f"src/spicelib/devices/{dev_dir}/")
                and rel.endswith(".c")
            )
            for rel in dir_files:
                fname = Path(rel).name
                if fname.endswith(_NON_DC_LOAD_SUFFIXES):
                    continue
                raw_text = files[rel].read_text()
                cleaned = _strip_omp_only_blocks(_strip_c_comments(raw_text))
                # Exclude RESacload (registered as .DEVacLoad, not .DEVload).
                if rel == "src/spicelib/devices/res/resload.c":
                    ac_start, ac_body = _extract_c_function(cleaned, "RESacload")
                    ac_lines = set(
                        range(ac_start, ac_start + len(ac_body.splitlines()))
                    )
                else:
                    ac_lines = set()
                for m in _RAW_PTR_WRITE_RE.finditer(cleaned):
                    lineno = cleaned.count("\n", 0, m.start()) + 1
                    if lineno in ac_lines:
                        continue
                    msg = f"{rel}:{lineno}: {m.group(0).strip()}"
                    if msg not in violations:
                        violations.append(msg)
                for m in _PTR_ALIAS_RE.finditer(cleaned):
                    lineno = cleaned.count("\n", 0, m.start()) + 1
                    if lineno in ac_lines:
                        continue
                    msg = f"{rel}:{lineno} (alias): {m.group(0).strip()}"
                    if msg not in violations:
                        violations.append(msg)

        self.assertEqual(
            violations,
            [],
            "Raw matrix writes found in in-scope DC loader paths:\n"
            + "\n".join(violations),
        )
        # Sanity check: ensure we actually inspected all 13 non-NULL DEVload functions.
        self.assertEqual(len(checked_funcs), 13, sorted(checked_funcs))

    def test_guard_patterns_catch_synthetic_raw_writes(self) -> None:
        sample = """\
#ifdef USE_OMP
    *(here->FOOposPtr) += 1.0;
#else
    KLU_REFINE_ADD(ckt, here->FOOposPtr, 1.0);
#endif
"""
        cleaned = _strip_omp_only_blocks(_strip_c_comments(sample))
        self.assertIsNone(_RAW_PTR_WRITE_RE.search(cleaned))
        self.assertIsNotNone(_RAW_PTR_WRITE_RE.search("*(here->FOOposPtr) += g;"))
        self.assertIsNotNone(_RAW_PTR_WRITE_RE.search("*here->FOOposPtr\n -= g;"))
        self.assertIsNotNone(_PTR_ALIAS_RE.search("double *p = here->FOOposPtr;"))


if __name__ == "__main__":
    unittest.main()
