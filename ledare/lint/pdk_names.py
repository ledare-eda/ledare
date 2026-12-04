# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The PDK names' check of Ledare's non-test sources and genrule commands,
which the `pdk_names` aspect runs on each of Ledare's targets
(pdk_names.bzl): it fails where a non-comment string literal or identifier
(or genrule command) names a PDK, by the PDK's name or its family's
(case-insensitively), or a PDK package prefix, as the PDKs' descriptors
give them (decisions/pdks_and_tools.md, "Ledare's non-test code names no
PDK or PDK package, ..."). A comment, a Python docstring (or another
standalone string expression), a Starlark `doc = ...` keyword argument,
or a Rust `#[doc = ...]` attribute may name one: it says what code does
rather than doing it. In Rust crates, `#[cfg(test)]` items and modules
(including out-of-line `#[cfg(test)] mod ...;`) are skipped.

    pdk_names --descriptor=<pdk>.binpb ... --out=<file> [--rust-root=<rs>]
        [--rust-data=<file>] ... [--cmd=<attr>:<text>] ... [<source> ...]

writes `--out` where no source or command names one, and else prints each
place.
"""

from __future__ import annotations

import argparse
import ast
import os
import re
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare.pdk import pdk_pb2

WHERE = (
    "Ledare's code names a PDK or a PDK package. Give what differs between "
    "PDKs to their packages, or to the DRC package's ledger; a test, a "
    "testonly target or a block's code may name one "
    "(decisions/pdks_and_tools.md, \"Ledare's non-test code names no PDK "
    'or PDK package, ...").'
)

PY_EXTENSIONS = frozenset({".py"})
RUST_EXTENSIONS = frozenset({".rs"})
JS_EXTENSIONS = frozenset({".js", ".mjs"})
CC_EXTENSIONS = frozenset({".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".hxx"})

_JS_REGEX_PRECEDING_KEYWORDS = frozenset(
    {
        "await",
        "case",
        "default",
        "delete",
        "do",
        "else",
        "export",
        "in",
        "instanceof",
        "new",
        "of",
        "return",
        "throw",
        "typeof",
        "void",
        "yield",
    }
)

_JS_CONDITION_KEYWORDS = frozenset({"for", "if", "while", "with"})

_RUST_LINE_CONTINUATION_RE = re.compile(r"\\\n[ \t]*")


def names(descriptors: Sequence[Path]) -> list[str]:
    """Each PDK's name and its family's, "gf180mcu" of gf180mcuD, from its
    compiled descriptor, so that a test of the family's name fails too."""
    found: set[str] = set()
    for path in descriptors:
        descriptor = pdk_pb2.Pdk.FromString(path.read_bytes())
        if not descriptor.name or not descriptor.family:
            raise ValueError(f"{path}: the descriptor names no PDK or family")
        found.update((descriptor.name, descriptor.family))
    if not found:
        raise ValueError("no PDK's descriptor was given")
    return sorted(found)


def _package_terms(packages: Sequence[str]) -> list[str]:
    terms: list[str] = []
    for pkg in packages:
        cleaned = pkg.strip("/")
        if cleaned:
            terms.append(f"//{cleaned}")
            terms.append(f"{cleaned}/")
    return terms


def _compiled_terms(
    pdks: Sequence[str],
    packages: Sequence[str] = (),
) -> list[tuple[str, str]]:
    seen: set[str] = set()
    result: list[tuple[str, str]] = []
    for term in (*pdks, *_package_terms(packages)):
        if term not in seen:
            seen.add(term)
            result.append((term, term.casefold()))
    return result


def _matched_terms(text: str, terms: Sequence[tuple[str, str]]) -> list[str]:
    folded = text.casefold()
    return [term for term, term_folded in terms if term_folded in folded]


def _record_multiline(
    text: str,
    start_line: int,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
    *,
    joined: str | None = None,
) -> None:
    matched_on_line: set[str] = set()
    for offset, piece in enumerate(text.split("\n")):
        for term in _matched_terms(piece, terms):
            found.add((start_line + offset, term))
            matched_on_line.add(term)
    if joined is not None:
        for term in _matched_terms(joined, terms):
            if term not in matched_on_line:
                found.add((start_line, term))


def _is_ident_start(ch: str) -> bool:
    return ch == "_" or ch.isalpha()


def _is_ident_continue(ch: str) -> bool:
    return ch == "_" or ch.isalnum()


def _is_js_ident_start(ch: str) -> bool:
    return ch in ("_", "$") or ch.isalpha()


def _is_js_ident_continue(ch: str) -> bool:
    return ch in ("_", "$") or ch.isalnum()


def _norm_path(path: Path) -> Path:
    return Path(os.path.normpath(str(path)))


def named(
    source: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
    allow_doc_kwargs: bool = False,
) -> list[tuple[int, str]]:
    """Each line of Python or Starlark `source` with a string literal or
    identifier that names one of `pdks` (case-insensitively) or one of
    `packages` (as `//<pkg>` or `<pkg>/`), skipping strings that stand alone
    as statements (docstrings) and, when `allow_doc_kwargs` is set,
    `doc = "..."` keyword arguments of Starlark rules, attributes, providers
    and macros."""
    tree = ast.parse(source)
    skipped: set[ast.AST] = {
        node.value
        for node in ast.walk(tree)
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)
    }
    if allow_doc_kwargs:
        skipped.update(
            kw.value
            for node in ast.walk(tree)
            if isinstance(node, ast.Call)
            for kw in node.keywords
            if kw.arg == "doc" and isinstance(kw.value, ast.Constant)
        )
    terms = _compiled_terms(pdks, packages)
    found: set[tuple[int, str]] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant) and node not in skipped:
            if isinstance(node.value, str):
                for term in _matched_terms(node.value, terms):
                    found.add((node.lineno, term))
            elif isinstance(node.value, bytes):
                for term in _matched_terms(node.value.decode("latin-1"), terms):
                    found.add((node.lineno, term))
        elif isinstance(node, ast.Name):
            for term in _matched_terms(node.id, terms):
                found.add((node.lineno, term))
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            for term in _matched_terms(node.name, terms):
                found.add((node.lineno, term))
        elif isinstance(node, ast.arg):
            for term in _matched_terms(node.arg, terms):
                found.add((node.lineno, term))
        elif isinstance(node, ast.Attribute):
            for term in _matched_terms(node.attr, terms):
                found.add((node.lineno, term))
        elif isinstance(node, ast.keyword) and node.arg is not None:
            for term in _matched_terms(node.arg, terms):
                found.add((node.lineno, term))
        elif isinstance(node, ast.alias):
            for part in (node.name, node.asname):
                if part is not None:
                    for term in _matched_terms(part, terms):
                        found.add((node.lineno, term))
        elif isinstance(node, ast.ImportFrom) and node.module is not None:
            for term in _matched_terms(node.module, terms):
                found.add((node.lineno, term))
        elif isinstance(node, (ast.Global, ast.Nonlocal)):
            for ident in node.names:
                for term in _matched_terms(ident, terms):
                    found.add((node.lineno, term))
    return sorted(found)


# ---------------------------------------------------------------------------
# Rust lexer and #[cfg(test)]-aware crate scanner
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class _RustToken:
    kind: str  # "IDENT", "RAW_IDENT", "STRING", "PUNCT"
    text: str
    line: int
    raw: str = ""


def _is_punct(tok: _RustToken, ch: str) -> bool:
    return tok.kind == "PUNCT" and tok.text == ch


def _is_punct_in(tok: _RustToken, chars: tuple[str, ...]) -> bool:
    return tok.kind == "PUNCT" and tok.text in chars


def _lex_rust_quoted(source: str, start: int, line: int) -> tuple[str, str, int, int]:
    """Lex a normal Rust string starting at the opening `"` at `start`."""
    n = len(source)
    i = start + 1
    out: list[str] = []
    raw: list[str] = []
    while i < n:
        ch = source[i]
        if ch == "\\":
            if i + 1 < n:
                nxt = source[i + 1]
                raw.append(ch)
                raw.append(nxt)
                if nxt == "\n":
                    line += 1
                    out.append("\n")
                else:
                    out.append(nxt)
                i += 2
            else:
                raw.append(ch)
                i += 1
            continue
        if ch == '"':
            return "".join(out), "".join(raw), i + 1, line
        if ch == "\n":
            line += 1
        out.append(ch)
        raw.append(ch)
        i += 1
    return "".join(out), "".join(raw), n, line


def _lex_rust_raw_string(
    source: str, quote_pos: int, hashes: int, line: int
) -> tuple[str, int, int]:
    """Lex a Rust raw string starting at the opening `"` at `quote_pos`."""
    n = len(source)
    closing = '"' + "#" * hashes
    end = source.find(closing, quote_pos + 1)
    if end == -1:
        content = source[quote_pos + 1 :]
        return content, n, line + content.count("\n")
    content = source[quote_pos + 1 : end]
    return content, end + len(closing), line + content.count("\n")


def _skip_rust_char_literal(source: str, quote_pos: int, line: int) -> tuple[int, int]:
    """Consume a Rust char/byte literal starting at `'` at `quote_pos`."""
    n = len(source)
    i = quote_pos + 1
    if i < n and source[i] == "\\":
        i += 1
        if i < n and source[i] == "u" and i + 1 < n and source[i + 1] == "{":
            close = source.find("}", i + 2)
            if close != -1:
                line += source[i : close + 1].count("\n")
                i = close + 1
        elif i < n:
            if source[i] == "\n":
                line += 1
            i += 1
        while i < n and source[i] not in ("'", "\n"):
            i += 1
        if i < n and source[i] == "'":
            i += 1
        return i, line
    if i + 1 < n and source[i] != "\n" and source[i + 1] == "'":
        return i + 2, line
    return quote_pos + 1, line


def _lex_rust(source: str) -> list[_RustToken]:
    tokens: list[_RustToken] = []
    n = len(source)
    i = 0
    line = 1
    while i < n:
        ch = source[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in (" ", "\t", "\r"):
            i += 1
            continue
        # Line comment (`//`, `///`, `//!`)
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            nl = source.find("\n", i + 2)
            if nl == -1:
                break
            line += 1
            i = nl + 1
            continue
        # Nested block comment (`/* ... */`)
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if source[i] == "\n":
                        line += 1
                    i += 1
            continue
        # Raw byte/C string: `br"..."`, `br#"..."#`, `cr"..."`, `cr#"..."#`
        if ch in ("b", "c") and i + 1 < n and source[i + 1] == "r":
            j = i + 2
            while j < n and source[j] == "#":
                j += 1
            if j < n and source[j] == '"':
                start_line = line
                content, i, line = _lex_rust_raw_string(source, j, j - (i + 2), line)
                tokens.append(_RustToken("STRING", content, start_line))
                continue
        # Raw string (`r"..."`, `r#"..."#`) or raw identifier (`r#ident`)
        if ch == "r" and i + 1 < n and source[i + 1] in ("#", '"'):
            j = i + 1
            while j < n and source[j] == "#":
                j += 1
            if j < n and source[j] == '"':
                start_line = line
                content, i, line = _lex_rust_raw_string(source, j, j - (i + 1), line)
                tokens.append(_RustToken("STRING", content, start_line))
                continue
            if j == i + 2 and j < n and _is_ident_start(source[j]):
                start_line = line
                k = j + 1
                while k < n and _is_ident_continue(source[k]):
                    k += 1
                tokens.append(_RustToken("RAW_IDENT", source[j:k], start_line))
                i = k
                continue
        # Byte/C string (`b"..."`, `c"..."`) or byte char literal (`b'...'`)
        if ch in ("b", "c") and i + 1 < n and source[i + 1] == '"':
            start_line = line
            content, raw, i, line = _lex_rust_quoted(source, i + 1, line)
            tokens.append(_RustToken("STRING", content, start_line, raw))
            continue
        if ch == "b" and i + 1 < n and source[i + 1] == "'":
            i, line = _skip_rust_char_literal(source, i + 1, line)
            continue
        # Normal string (`"..."`)
        if ch == '"':
            start_line = line
            content, raw, i, line = _lex_rust_quoted(source, i, line)
            tokens.append(_RustToken("STRING", content, start_line, raw))
            continue
        # Char literal vs lifetime (`'a`, `'x'`, `'\''`)
        if ch == "'":
            if i + 1 < n and source[i + 1] == "\\":
                i, line = _skip_rust_char_literal(source, i, line)
                continue
            if i + 2 < n and source[i + 1] != "\n" and source[i + 2] == "'":
                i += 3
                continue
            tokens.append(_RustToken("PUNCT", "'", line))
            i += 1
            continue
        # Identifier
        if _is_ident_start(ch):
            start_line = line
            j = i + 1
            while j < n and _is_ident_continue(source[j]):
                j += 1
            tokens.append(_RustToken("IDENT", source[i:j], start_line))
            i = j
            continue
        # Punctuation / numbers
        tokens.append(_RustToken("PUNCT", ch, line))
        i += 1
    return tokens


_MATCHING_CLOSER = {"(": ")", "[": "]", "{": "}"}


def _find_matching(tokens: Sequence[_RustToken], open_idx: int, end: int) -> int:
    opener = tokens[open_idx].text
    closer = _MATCHING_CLOSER[opener]
    depth = 1
    i = open_idx + 1
    while i < end:
        tok = tokens[i]
        if tok.kind == "PUNCT":
            if tok.text == opener:
                depth += 1
            elif tok.text == closer:
                depth -= 1
                if depth == 0:
                    return i
        i += 1
    return end - 1


def _split_top_level_commas(tokens: Sequence[_RustToken]) -> list[list[_RustToken]]:
    parts: list[list[_RustToken]] = []
    current: list[_RustToken] = []
    depth = 0
    for tok in tokens:
        if _is_punct_in(tok, ("(", "[", "{")):
            depth += 1
            current.append(tok)
        elif _is_punct_in(tok, (")", "]", "}")):
            depth -= 1
            current.append(tok)
        elif _is_punct(tok, ",") and depth == 0:
            if current:
                parts.append(current)
                current = []
        else:
            current.append(tok)
    if current:
        parts.append(current)
    return parts


def _eval_cfg_in_prod(tokens: Sequence[_RustToken]) -> bool | None:
    """Evaluate a Rust `cfg(...)` predicate in production (`test = False`) using
    three-valued Kleene logic (`False` means impossible outside `cfg(test)`,
    `True` means unconditionally enabled outside `cfg(test)`, `None` unknown)."""
    if len(tokens) == 1 and tokens[0].kind == "IDENT" and tokens[0].text == "test":
        return False
    if (
        len(tokens) >= 3
        and tokens[0].kind == "IDENT"
        and _is_punct(tokens[1], "(")
        and _is_punct(tokens[-1], ")")
    ):
        op = tokens[0].text
        args = _split_top_level_commas(tokens[2:-1])
        if op == "not" and len(args) == 1:
            inner = _eval_cfg_in_prod(args[0])
            return None if inner is None else not inner
        if op == "all":
            vals = [_eval_cfg_in_prod(part) for part in args]
            if any(v is False for v in vals):
                return False
            if all(v is True for v in vals):
                return True
            return None
        if op == "any":
            vals = [_eval_cfg_in_prod(part) for part in args]
            if any(v is True for v in vals):
                return True
            if all(v is False for v in vals):
                return False
            return None
    return None


def _is_cfg_test_expr(tokens: Sequence[_RustToken]) -> bool:
    return _eval_cfg_in_prod(tokens) is False


def _is_cfg_test_attr(attr_tokens: Sequence[_RustToken]) -> bool:
    if (
        len(attr_tokens) >= 3
        and attr_tokens[0].kind == "IDENT"
        and attr_tokens[0].text == "cfg"
        and _is_punct(attr_tokens[1], "(")
        and _is_punct(attr_tokens[-1], ")")
    ):
        return _is_cfg_test_expr(attr_tokens[2:-1])
    return False


def _is_doc_attr(attr_tokens: Sequence[_RustToken]) -> bool:
    return (
        len(attr_tokens) >= 3
        and attr_tokens[0].kind == "IDENT"
        and attr_tokens[0].text == "doc"
        and _is_punct(attr_tokens[1], "=")
    )


def _is_cfg_test_cfg_attr(attr_tokens: Sequence[_RustToken]) -> bool:
    """Whether `attr_tokens` is `cfg_attr(COND, ...)` whose `COND` is test-only."""
    if (
        len(attr_tokens) >= 3
        and attr_tokens[0].kind == "IDENT"
        and attr_tokens[0].text == "cfg_attr"
        and _is_punct(attr_tokens[1], "(")
        and _is_punct(attr_tokens[-1], ")")
    ):
        parts = _split_top_level_commas(attr_tokens[2:-1])
        return bool(parts) and _is_cfg_test_expr(parts[0])
    return False


def _collect_cfg_attr_paths(
    attr_tokens: Sequence[_RustToken],
    *,
    always: bool,
    unconditional: list[str],
    conditional: list[str],
) -> None:
    """Recursively collect `path = "..."` targets inside non-test-only `cfg_attr`
    in source order, stopping once an unconditional production `path` is found."""
    if unconditional:
        return
    if (
        len(attr_tokens) == 3
        and attr_tokens[0].kind == "IDENT"
        and attr_tokens[0].text == "path"
        and _is_punct(attr_tokens[1], "=")
        and attr_tokens[2].kind == "STRING"
    ):
        (unconditional if always else conditional).append(attr_tokens[2].text)
        return
    if (
        len(attr_tokens) >= 3
        and attr_tokens[0].kind == "IDENT"
        and attr_tokens[0].text == "cfg_attr"
        and _is_punct(attr_tokens[1], "(")
        and _is_punct(attr_tokens[-1], ")")
    ):
        parts = _split_top_level_commas(attr_tokens[2:-1])
        if len(parts) < 2:
            return
        cond = _eval_cfg_in_prod(parts[0])
        if cond is False:
            return
        child_always = always and (cond is True)
        for sub_attr in parts[1:]:
            _collect_cfg_attr_paths(
                sub_attr,
                always=child_always,
                unconditional=unconditional,
                conditional=conditional,
            )
            if unconditional:
                return


def _extract_path_attrs(
    attrs: Sequence[Sequence[_RustToken]],
) -> tuple[str | None, list[str]]:
    """Return `(unconditional_path, cfg_attr_paths)` from an outer attribute group.

    In each configuration, the first `path` attribute in source order (after
    expanding `cfg_attr`) decides the module's file. A `#[cfg_attr(COND, path = "...")]`
    whose `COND` is unconditionally true outside `cfg(test)` (such as `not(test)`)
    acts as an unconditional override when no earlier `path` applies, and any
    attributes after the first unconditional production `path` are ignored."""
    unconditional_list: list[str] = []
    conditional: list[str] = []
    for attr in attrs:
        if unconditional_list:
            break
        if (
            len(attr) == 3
            and attr[0].kind == "IDENT"
            and attr[0].text == "path"
            and _is_punct(attr[1], "=")
            and attr[2].kind == "STRING"
        ):
            unconditional_list.append(attr[2].text)
        elif (
            len(attr) >= 3
            and attr[0].kind == "IDENT"
            and attr[0].text == "cfg_attr"
            and _is_punct(attr[1], "(")
            and _is_punct(attr[-1], ")")
        ):
            _collect_cfg_attr_paths(
                attr,
                always=True,
                unconditional=unconditional_list,
                conditional=conditional,
            )
    unconditional = unconditional_list[0] if unconditional_list else None
    return unconditional, conditional


def _skip_until_semicolon(tokens: Sequence[_RustToken], i: int, end: int) -> int:
    while i < end:
        tok = tokens[i]
        if _is_punct(tok, ";"):
            return i + 1
        if _is_punct_in(tok, ("{", "(", "[")):
            i = _find_matching(tokens, i, end) + 1
            continue
        i += 1
    return end


def _skip_rust_item(tokens: Sequence[_RustToken], i: int, end: int) -> int:
    j = i
    if j < end and tokens[j].kind == "IDENT" and tokens[j].text == "pub":
        j += 1
        if j < end and _is_punct(tokens[j], "("):
            j = _find_matching(tokens, j, end) + 1
    while j < end and tokens[j].kind == "IDENT":
        word = tokens[j].text
        if word in ("default", "async", "unsafe"):
            j += 1
        elif word == "const":
            k = j + 1
            while (
                k < end
                and tokens[k].kind == "IDENT"
                and tokens[k].text in ("unsafe", "extern")
            ):
                k += 1
                if k < end and tokens[k].kind == "STRING":
                    k += 1
            if k < end and tokens[k].kind == "IDENT" and tokens[k].text == "fn":
                j += 1
            else:
                break
        elif word == "extern":
            j += 1
            if j < end and tokens[j].kind == "STRING":
                j += 1
            if j < end and _is_punct(tokens[j], "{"):
                return _find_matching(tokens, j, end) + 1
            if j < end and tokens[j].kind == "IDENT" and tokens[j].text == "crate":
                break
        else:
            break

    if j >= end:
        return end

    lead = tokens[j]
    if lead.kind == "IDENT" and lead.text in (
        "use",
        "const",
        "static",
        "type",
        "let",
        "crate",
    ):
        return _skip_until_semicolon(tokens, j, end)

    if lead.kind == "IDENT" and lead.text in (
        "fn",
        "struct",
        "enum",
        "union",
        "trait",
        "impl",
        "mod",
    ):
        k = j + 1
        while k < end:
            tok = tokens[k]
            if _is_punct(tok, ";"):
                return k + 1
            if _is_punct(tok, "{"):
                return _find_matching(tokens, k, end) + 1
            if _is_punct_in(tok, ("(", "[")):
                k = _find_matching(tokens, k, end) + 1
                continue
            k += 1
        return end

    if (
        lead.kind == "IDENT"
        and lead.text == "macro_rules"
        and j + 2 < end
        and _is_punct(tokens[j + 1], "!")
    ):
        k = j + 3
        if k < end and _is_punct(tokens[k], "{"):
            return _find_matching(tokens, k, end) + 1
        if k < end and _is_punct_in(tokens[k], ("(", "[")):
            k = _find_matching(tokens, k, end) + 1
            if k < end and _is_punct(tokens[k], ";"):
                k += 1
            return k

    if _is_punct(lead, "{"):
        return _find_matching(tokens, j, end) + 1

    # Macro invocation: `path::to::mac! { ... }` or `mac!(...);`
    k = j
    while k < end and (
        tokens[k].kind in ("IDENT", "RAW_IDENT") or _is_punct(tokens[k], ":")
    ):
        k += 1
    if (
        k < end
        and _is_punct(tokens[k], "!")
        and k + 1 < end
        and _is_punct_in(tokens[k + 1], ("{", "(", "["))
    ):
        delim = tokens[k + 1].text
        after = _find_matching(tokens, k + 1, end) + 1
        if delim != "{" and after < end and _is_punct_in(tokens[after], (";", ",")):
            after += 1
        return after

    # Fallback: struct field, enum variant, match arm, or statement
    k = j
    while k < end:
        tok = tokens[k]
        if _is_punct_in(tok, (";", ",")):
            return k + 1
        if _is_punct_in(tok, ("{", "(", "[")):
            k = _find_matching(tokens, k, end) + 1
            continue
        if _is_punct_in(tok, ("}", ")", "]")):
            return k
        k += 1
    return end


def _check_rust_token(
    tok: _RustToken,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
) -> None:
    if tok.kind in ("IDENT", "RAW_IDENT"):
        for term in _matched_terms(tok.text, terms):
            found.add((tok.line, term))
    elif tok.kind == "STRING":
        joined = _RUST_LINE_CONTINUATION_RE.sub("", tok.raw) if tok.raw else None
        _record_multiline(tok.text, tok.line, terms, found, joined=joined)


@dataclass(frozen=True)
class _RustChildMod:
    name: str
    path_attr: str | None
    cfg_attr_paths: tuple[str, ...]
    mod_dirs: tuple[Path, ...]
    file_dir: Path
    in_inline_mod: bool


@dataclass(frozen=True)
class _RustInclude:
    macro: str
    rel_path: str
    file_dir: Path


def _walk_rust_region(
    tokens: Sequence[_RustToken],
    start: int,
    end: int,
    *,
    mod_dirs: tuple[Path, ...],
    file_dir: Path,
    in_inline_mod: bool,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
    child_mods: list[_RustChildMod],
    includes: list[_RustInclude],
) -> None:
    i = start
    # Inner attributes `#![...]` at the start of a file or block.
    while (
        i + 2 < end
        and _is_punct(tokens[i], "#")
        and _is_punct(tokens[i + 1], "!")
        and _is_punct(tokens[i + 2], "[")
    ):
        close_idx = _find_matching(tokens, i + 2, end)
        inner = tokens[i + 3 : close_idx]
        if _is_cfg_test_attr(inner):
            return
        if not _is_doc_attr(inner) and not _is_cfg_test_cfg_attr(inner):
            for tok in inner:
                _check_rust_token(tok, terms, found)
        i = close_idx + 1

    pending_path: str | None = None
    pending_cfg_paths: list[str] = []
    while i < end:
        tok = tokens[i]
        # Contiguous outer attributes `#[...] #[...] ...`
        if _is_punct(tok, "#") and i + 1 < end and _is_punct(tokens[i + 1], "["):
            attrs: list[Sequence[_RustToken]] = []
            j = i
            while (
                j + 1 < end
                and _is_punct(tokens[j], "#")
                and _is_punct(tokens[j + 1], "[")
            ):
                close_idx = _find_matching(tokens, j + 1, end)
                attrs.append(tokens[j + 2 : close_idx])
                j = close_idx + 1
            if any(_is_cfg_test_attr(attr) for attr in attrs):
                i = _skip_rust_item(tokens, j, end)
                pending_path = None
                pending_cfg_paths = []
                continue
            for attr in attrs:
                if not _is_doc_attr(attr) and not _is_cfg_test_cfg_attr(attr):
                    for atok in attr:
                        _check_rust_token(atok, terms, found)
            pending_path, pending_cfg_paths = _extract_path_attrs(attrs)
            i = j
            continue

        # Visibility before an item: preserve pending path attrs across `pub` / `pub(...)`.
        if (
            tok.kind == "IDENT"
            and tok.text == "pub"
            and (pending_path is not None or pending_cfg_paths)
        ):
            i += 1
            if i < end and _is_punct(tokens[i], "("):
                close_idx = _find_matching(tokens, i, end)
                for ptok in tokens[i + 1 : close_idx]:
                    _check_rust_token(ptok, terms, found)
                i = close_idx + 1
            continue

        # Module declaration: `mod name;` or `mod name { ... }`
        if (
            tok.kind == "IDENT"
            and tok.text == "mod"
            and i + 2 < end
            and tokens[i + 1].kind in ("IDENT", "RAW_IDENT")
            and _is_punct_in(tokens[i + 2], (";", "{"))
        ):
            mod_name_tok = tokens[i + 1]
            _check_rust_token(mod_name_tok, terms, found)
            if _is_punct(tokens[i + 2], ";"):
                child_mods.append(
                    _RustChildMod(
                        name=mod_name_tok.text,
                        path_attr=pending_path,
                        cfg_attr_paths=tuple(pending_cfg_paths),
                        mod_dirs=mod_dirs,
                        file_dir=file_dir,
                        in_inline_mod=in_inline_mod,
                    )
                )
                pending_path = None
                pending_cfg_paths = []
                i += 3
                continue
            close_idx = _find_matching(tokens, i + 2, end)
            bases = mod_dirs if in_inline_mod else (file_dir,)
            inner_dirs_list: list[Path] = []
            if pending_path is not None:
                inner_dirs_list.extend(base / pending_path for base in bases)
            else:
                inner_dirs_list.extend(d / mod_name_tok.text for d in mod_dirs)
            for cfg_p in pending_cfg_paths:
                inner_dirs_list.extend(base / cfg_p for base in bases)
            pending_path = None
            pending_cfg_paths = []
            _walk_rust_region(
                tokens,
                i + 3,
                close_idx,
                mod_dirs=tuple(dict.fromkeys(inner_dirs_list)),
                file_dir=file_dir,
                in_inline_mod=True,
                terms=terms,
                found=found,
                child_mods=child_mods,
                includes=includes,
            )
            i = close_idx + 1
            continue

        # `include!("...")`, `include_str!("...")`, `include_bytes!("...")`
        # (with optional trailing comma).
        if (
            tok.kind == "IDENT"
            and tok.text in ("include", "include_str", "include_bytes")
            and i + 2 < end
            and _is_punct(tokens[i + 1], "!")
            and _is_punct_in(tokens[i + 2], ("(", "[", "{"))
        ):
            close_idx = _find_matching(tokens, i + 2, end)
            inner = tokens[i + 3 : close_idx]
            if (
                inner
                and inner[0].kind == "STRING"
                and (len(inner) == 1 or (len(inner) == 2 and _is_punct(inner[1], ",")))
            ):
                includes.append(
                    _RustInclude(
                        macro=tok.text,
                        rel_path=inner[0].text,
                        file_dir=file_dir,
                    )
                )
            for itok in inner:
                _check_rust_token(itok, terms, found)
            pending_path = None
            pending_cfg_paths = []
            i = close_idx + 1
            continue

        # Nested brace block (fn body, impl, struct, enum, etc.)
        if _is_punct(tok, "{"):
            close_idx = _find_matching(tokens, i, end)
            pending_path = None
            pending_cfg_paths = []
            _walk_rust_region(
                tokens,
                i + 1,
                close_idx,
                mod_dirs=mod_dirs,
                file_dir=file_dir,
                in_inline_mod=in_inline_mod,
                terms=terms,
                found=found,
                child_mods=child_mods,
                includes=includes,
            )
            i = close_idx + 1
            continue

        _check_rust_token(tok, terms, found)
        pending_path = None
        pending_cfg_paths = []
        i += 1


def named_rust(
    source: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
) -> list[tuple[int, str]]:
    """Each line of Rust `source` with a non-comment string literal or
    identifier naming one of `pdks` (case-insensitively) or `packages`,
    skipping `#[cfg(test)]` items and `#[doc = ...]` attributes."""
    terms = _compiled_terms(pdks, packages)
    tokens = _lex_rust(source)
    found: set[tuple[int, str]] = set()
    _walk_rust_region(
        tokens,
        0,
        len(tokens),
        mod_dirs=(Path("."),),
        file_dir=Path("."),
        in_inline_mod=False,
        terms=terms,
        found=found,
        child_mods=[],
        includes=[],
    )
    return sorted(found)


def _resolve_rust_path_candidates(
    rel: str,
    primary_bases: Sequence[Path],
    secondary_bases: Sequence[Path],
    available: dict[Path, Path],
) -> list[Path]:
    """Resolve `#[path = rel]` against every directory in `primary_bases`,
    falling back to `secondary_bases` only if no primary base matches."""
    matches: list[Path] = []
    seen: set[Path] = set()
    for base_group in (primary_bases, secondary_bases):
        for base in base_group:
            candidate = _norm_path(base / rel)
            found_path: Path | None = None
            if candidate in available:
                found_path = available[candidate]
            elif candidate.is_file():
                found_path = candidate
            if found_path is not None and candidate not in seen:
                seen.add(candidate)
                matches.append(found_path)
        if matches:
            return matches
    return matches


def _resolve_rust_mods(
    child: _RustChildMod, available: dict[Path, Path]
) -> list[tuple[Path, bool]]:
    """Resolve an out-of-line `mod` declaration to all reachable
    `(path, loaded_via_path_attr)` targets (including `cfg_attr` paths)."""
    resolved: list[tuple[Path, bool]] = []
    seen: set[tuple[Path, bool]] = set()

    def add(path: Path | None, via_path_attr: bool) -> None:
        if path is None:
            return
        key = (_norm_path(path), via_path_attr)
        if key not in seen:
            seen.add(key)
            resolved.append((path, via_path_attr))

    primary_bases = child.mod_dirs if child.in_inline_mod else (child.file_dir,)
    secondary_bases = (child.file_dir,) if child.in_inline_mod else child.mod_dirs

    if child.path_attr is not None:
        for path in _resolve_rust_path_candidates(
            child.path_attr, primary_bases, secondary_bases, available
        ):
            add(path, True)
    else:
        for mod_dir in child.mod_dirs:
            for candidate in (
                _norm_path(mod_dir / f"{child.name}.rs"),
                _norm_path(mod_dir / child.name / "mod.rs"),
            ):
                if candidate in available:
                    add(available[candidate], False)
                    break
                if candidate.is_file():
                    add(candidate, False)
                    break

    for cfg_path in child.cfg_attr_paths:
        for path in _resolve_rust_path_candidates(
            cfg_path, primary_bases, secondary_bases, available
        ):
            add(path, True)

    return resolved


def named_rust_crate(
    root: Path,
    srcs: Sequence[Path],
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
    compile_data: Sequence[Path] = (),
) -> list[tuple[Path, int, str]]:
    """Scan a Rust crate starting from `root`, following non-`#[cfg(test)]`
    out-of-line `mod` declarations (including `#[cfg_attr(..., path = "...")]`)
    and `include!` / `include_str!` / `include_bytes!` files (including those
    supplied via `compile_data`)."""
    terms = _compiled_terms(pdks, packages)
    available_srcs: dict[Path, Path] = {_norm_path(src): src for src in srcs}
    available_srcs.setdefault(_norm_path(root), root)
    available_data: dict[Path, Path] = dict(available_srcs)
    for data_file in compile_data:
        available_data.setdefault(_norm_path(data_file), data_file)
    visited: set[tuple[Path, tuple[Path, ...]]] = set()
    visited_data: set[Path] = set()
    results_set: set[tuple[Path, int, str]] = set()

    def scan_file(
        path: Path,
        *,
        is_root: bool,
        via_path_attr: bool,
        override_mod_dirs: tuple[Path, ...] | None = None,
    ) -> None:
        key = _norm_path(path)
        file_dir = key.parent
        if override_mod_dirs is not None:
            mod_dirs = override_mod_dirs
        elif is_root or via_path_attr or key.name == "mod.rs":
            mod_dirs = (file_dir,)
        else:
            mod_dirs = (file_dir / key.stem,)
        visit_key = (key, mod_dirs)
        if visit_key in visited:
            return
        visited.add(visit_key)

        tokens = _lex_rust(path.read_text(encoding="utf-8"))
        found: set[tuple[int, str]] = set()
        child_mods: list[_RustChildMod] = []
        includes: list[_RustInclude] = []
        _walk_rust_region(
            tokens,
            0,
            len(tokens),
            mod_dirs=mod_dirs,
            file_dir=file_dir,
            in_inline_mod=False,
            terms=terms,
            found=found,
            child_mods=child_mods,
            includes=includes,
        )
        for line, term in sorted(found):
            results_set.add((path, line, term))

        for child in child_mods:
            for child_path, used_path_attr in _resolve_rust_mods(child, available_srcs):
                scan_file(child_path, is_root=False, via_path_attr=used_path_attr)

        for inc in includes:
            inc_key = _norm_path(inc.file_dir / inc.rel_path)
            inc_path = available_data.get(inc_key)
            if inc_path is None:
                continue
            if inc.macro == "include":
                scan_file(
                    inc_path,
                    is_root=False,
                    via_path_attr=False,
                    override_mod_dirs=mod_dirs,
                )
            elif inc_key not in visited_data:
                visited_data.add(inc_key)
                if inc.macro == "include_str":
                    text = inc_path.read_text(encoding="utf-8", errors="ignore")
                else:
                    text = inc_path.read_bytes().decode("latin-1")
                inc_found: set[tuple[int, str]] = set()
                _record_multiline(text, 1, terms, inc_found)
                for line, term in sorted(inc_found):
                    results_set.add((inc_path, line, term))

    scan_file(root, is_root=True, via_path_attr=False)
    return sorted(results_set, key=lambda item: (str(item[0]), item[1], item[2]))


# ---------------------------------------------------------------------------
# JavaScript / MJS scanner
# ---------------------------------------------------------------------------


def _scan_js_template(
    source: str,
    start: int,
    line: int,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
) -> tuple[int, int, bool]:
    """Scan a JS template literal chunk starting at `start` (right after `` ` ``
    or `}`). Returns `(next_index, line, entered_expr)`."""
    n = len(source)
    i = start
    chunk_line = line
    buf: list[str] = []
    while i < n:
        ch = source[i]
        if ch == "\\":
            if i + 1 < n:
                nxt = source[i + 1]
                if nxt == "\n":
                    line += 1
                    buf.append("\n")
                else:
                    buf.append(nxt)
                i += 2
            else:
                i += 1
            continue
        if ch == "`":
            _record_multiline("".join(buf), chunk_line, terms, found)
            return i + 1, line, False
        if ch == "$" and i + 1 < n and source[i + 1] == "{":
            _record_multiline("".join(buf), chunk_line, terms, found)
            return i + 2, line, True
        if ch == "\n":
            line += 1
        buf.append(ch)
        i += 1
    _record_multiline("".join(buf), chunk_line, terms, found)
    return n, line, False


def named_js(
    source: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
) -> list[tuple[int, str]]:
    """Each line of JavaScript/MJS `source` with a non-comment string literal,
    template literal, regex literal, or identifier naming one of `pdks`
    (case-insensitively) or `packages`."""
    terms = _compiled_terms(pdks, packages)
    found: set[tuple[int, str]] = set()
    n = len(source)
    i = 0
    line = 1
    # Optional `#!...` hashbang on line 1.
    if source.startswith("#!"):
        nl = source.find("\n")
        if nl == -1:
            return []
        line = 2
        i = nl + 1

    prev_kind: str | None = None
    prev_was_dot = False
    brace_depth = 0
    template_brace_stack: list[int] = []
    paren_stack: list[bool] = []

    while i < n:
        ch = source[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in (" ", "\t", "\r", "\f", "\v"):
            i += 1
            continue
        # Line comment
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            nl = source.find("\n", i + 2)
            if nl == -1:
                break
            line += 1
            i = nl + 1
            continue
        # Block comment
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            end = source.find("*/", i + 2)
            if end == -1:
                break
            line += source[i + 2 : end].count("\n")
            i = end + 2
            continue
        # Regex literal vs division `/`
        if ch == "/":
            can_start_regex = prev_kind not in (
                "IDENT_VALUE",
                "NUMBER",
                "STRING",
                "CLOSE_PAREN",
                "CLOSE_BRACKET",
                "INC_DEC",
                "REGEX",
            )
            if can_start_regex:
                start_line = line
                j = i + 1
                in_class = False
                buf: list[str] = []
                while j < n:
                    rc = source[j]
                    if rc == "\\" and j + 1 < n:
                        buf.append(rc)
                        buf.append(source[j + 1])
                        if source[j + 1] == "\n":
                            line += 1
                        j += 2
                        continue
                    if rc == "[":
                        in_class = True
                    elif rc == "]":
                        in_class = False
                    elif rc == "/" and not in_class:
                        j += 1
                        while j < n and source[j].isalpha():
                            j += 1
                        break
                    elif rc == "\n":
                        line += 1
                        break
                    buf.append(rc)
                    j += 1
                _record_multiline("".join(buf), start_line, terms, found)
                i = j
                prev_kind = "REGEX"
                prev_was_dot = False
                continue
            i += 1
            prev_kind = "PUNCT"
            prev_was_dot = False
            continue
        # Single- or double-quoted string
        if ch in ("'", '"'):
            quote = ch
            start_line = line
            j = i + 1
            buf = []
            while j < n:
                sc = source[j]
                if sc == "\\":
                    if j + 1 < n:
                        nxt = source[j + 1]
                        if nxt == "\n":
                            line += 1
                        else:
                            buf.append(nxt)
                        j += 2
                    else:
                        j += 1
                    continue
                if sc == quote:
                    j += 1
                    break
                if sc == "\n":
                    line += 1
                buf.append(sc)
                j += 1
            _record_multiline("".join(buf), start_line, terms, found)
            i = j
            prev_kind = "STRING"
            prev_was_dot = False
            continue
        # Template literal
        if ch == "`":
            i, line, entered_expr = _scan_js_template(source, i + 1, line, terms, found)
            if entered_expr:
                template_brace_stack.append(brace_depth)
                brace_depth += 1
                prev_kind = "PUNCT"
            else:
                prev_kind = "STRING"
            prev_was_dot = False
            continue
        if ch == "{":
            brace_depth += 1
            i += 1
            prev_kind = "PUNCT"
            prev_was_dot = False
            continue
        if ch == "}":
            brace_depth -= 1
            if template_brace_stack and brace_depth == template_brace_stack[-1]:
                template_brace_stack.pop()
                i, line, entered_expr = _scan_js_template(
                    source, i + 1, line, terms, found
                )
                if entered_expr:
                    template_brace_stack.append(brace_depth)
                    brace_depth += 1
                    prev_kind = "PUNCT"
                else:
                    prev_kind = "STRING"
                prev_was_dot = False
                continue
            i += 1
            prev_kind = "PUNCT"
            prev_was_dot = False
            continue
        # Numbers
        if ch.isdigit() or (ch == "." and i + 1 < n and source[i + 1].isdigit()):
            j = i + 1
            while j < n and (
                source[j].isalnum()
                or source[j] in ("_", ".")
                or (source[j] in ("+", "-") and j > i and source[j - 1] in ("e", "E"))
            ):
                j += 1
            i = j
            prev_kind = "NUMBER"
            prev_was_dot = False
            continue
        # Identifiers
        if _is_js_ident_start(ch):
            start_line = line
            j = i + 1
            while j < n and _is_js_ident_continue(source[j]):
                j += 1
            ident = source[i:j]
            for term in _matched_terms(ident, terms):
                found.add((start_line, term))
            if not prev_was_dot and ident in _JS_CONDITION_KEYWORDS:
                prev_kind = "COND_KEYWORD"
            elif not prev_was_dot and ident == "await" and prev_kind == "COND_KEYWORD":
                prev_kind = "COND_KEYWORD"
            elif not prev_was_dot and ident in _JS_REGEX_PRECEDING_KEYWORDS:
                prev_kind = "KEYWORD"
            else:
                prev_kind = "IDENT_VALUE"
            prev_was_dot = False
            i = j
            continue
        # `++` / `--`
        if ch in ("+", "-") and i + 1 < n and source[i + 1] == ch:
            i += 2
            prev_kind = "INC_DEC"
            prev_was_dot = False
            continue
        if ch == "(":
            paren_stack.append(prev_kind == "COND_KEYWORD")
            prev_kind = "PUNCT"
            prev_was_dot = False
        elif ch == ")":
            is_cond = paren_stack.pop() if paren_stack else False
            prev_kind = "COND_CLOSE_PAREN" if is_cond else "CLOSE_PAREN"
            prev_was_dot = False
        elif ch == "]":
            prev_kind = "CLOSE_BRACKET"
            prev_was_dot = False
        elif ch in (".", "#"):
            prev_kind = "PUNCT"
            prev_was_dot = True
        else:
            prev_kind = "PUNCT"
            prev_was_dot = False
        i += 1
    return sorted(found)


# ---------------------------------------------------------------------------
# C / C++ scanner
# ---------------------------------------------------------------------------


def _cc_skip_splice(source: str, i: int, line: int) -> tuple[int, int]:
    """Skip zero or more C/C++ backslash-newline physical line splices at `i`."""
    n = len(source)
    while i < n and source[i] == "\\":
        if i + 1 < n and source[i + 1] == "\n":
            line += 1
            i += 2
        elif i + 2 < n and source[i + 1] == "\r" and source[i + 2] == "\n":
            line += 1
            i += 3
        else:
            break
    return i, line


def _cc_skip_block_comment(source: str, start: int, line: int) -> tuple[int, int]:
    """Consume a C/C++ block comment starting right after `/*`, honoring
    backslash-newline line splices inside the `*/` terminator."""
    n = len(source)
    i = start
    prev_star = False
    while i < n:
        i, line = _cc_skip_splice(source, i, line)
        if i >= n:
            return n, line
        ch = source[i]
        if prev_star and ch == "/":
            return i + 1, line
        prev_star = ch == "*"
        if ch == "\n":
            line += 1
        i += 1
    return n, line


_CC_RAW_STRING_PREFIXES = ("R", "u8R", "uR", "UR", "LR")
_CC_STRING_PREFIXES = ("u8", "u", "U", "L")


def _cc_lex_raw_string(
    source: str,
    quote_pos: int,
    line: int,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
) -> tuple[int, int]:
    """Scan a C++ raw string literal starting at `quote_pos` (`"`)."""
    start_line = line
    paren = source.find("(", quote_pos + 1)
    if paren == -1:
        return len(source), line
    delim = source[quote_pos + 1 : paren]
    closing = ")" + delim + '"'
    end = source.find(closing, paren + 1)
    if end == -1:
        content = source[paren + 1 :]
        _record_multiline(content, start_line, terms, found)
        return len(source), line + content.count("\n")
    content = source[paren + 1 : end]
    _record_multiline(content, start_line, terms, found)
    return end + len(closing), line + content.count("\n")


def _cc_lex_quoted_string(
    source: str,
    quote_pos: int,
    line: int,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
) -> tuple[int, int]:
    """Scan a C/C++ normal string literal starting at `quote_pos` (`"`)."""
    n = len(source)
    start_line = line
    j = quote_pos + 1
    buf: list[str] = []
    while j < n:
        sc = source[j]
        if sc == "\\":
            if j + 1 < n:
                nxt = source[j + 1]
                if nxt == "\n":
                    line += 1
                elif nxt == "\r" and j + 2 < n and source[j + 2] == "\n":
                    line += 1
                    j += 3
                    continue
                else:
                    buf.append(nxt)
                j += 2
            else:
                j += 1
            continue
        if sc == '"':
            j += 1
            break
        if sc == "\n":
            line += 1
        buf.append(sc)
        j += 1
    _record_multiline("".join(buf), start_line, terms, found)
    return j, line


def _cc_string_prefix_end(source: str, i: int) -> tuple[int, bool] | None:
    """If a C/C++ string literal begins at `i`, return `(quote_pos, is_raw)`."""
    n = len(source)
    for prefix in ("u8", "u", "U", "L", ""):
        p_end = i + len(prefix)
        if prefix and not source.startswith(prefix, i):
            continue
        if p_end < n and source[p_end] == '"':
            return p_end, False
        if p_end + 1 < n and source[p_end] == "R" and source[p_end + 1] == '"':
            return p_end + 1, True
    return None


def _cc_skip_pp_space(source: str, i: int, line: int) -> tuple[int, int]:
    """Skip horizontal whitespace, backslash-newline splices, and `/* ... */`
    block comments within a C/C++ preprocessor directive."""
    n = len(source)
    while i < n:
        i, line = _cc_skip_splice(source, i, line)
        if i >= n:
            break
        if source[i] in (" ", "\t", "\r", "\f", "\v"):
            i += 1
            continue
        if source[i] == "/":
            nxt_idx, nxt_line = _cc_skip_splice(source, i + 1, line)
            if nxt_idx < n and source[nxt_idx] == "*":
                i, line = _cc_skip_block_comment(source, nxt_idx + 1, nxt_line)
                continue
        break
    return i, line


def _cc_scan_include_angle(
    source: str,
    hash_pos: int,
    line: int,
    terms: Sequence[tuple[str, str]],
    found: set[tuple[int, str]],
) -> tuple[int, int] | None:
    """If `#` at `hash_pos` begins `#include <...>` (or `#include_next <...>`),
    scan the angle-bracketed header path and return `(next_index, line)`."""
    n = len(source)
    i, line = _cc_skip_pp_space(source, hash_pos + 1, line)
    dir_chars: list[str] = []
    while i < n:
        i, line = _cc_skip_splice(source, i, line)
        if i < n and _is_ident_continue(source[i]):
            dir_chars.append(source[i])
            i += 1
        else:
            break
    directive = "".join(dir_chars)
    if directive not in ("include", "include_next"):
        return None
    i, line = _cc_skip_pp_space(source, i, line)
    if i >= n or source[i] != "<":
        return None
    start_line = line
    i += 1
    buf: list[str] = []
    while i < n:
        i, line = _cc_skip_splice(source, i, line)
        if i >= n:
            break
        hc = source[i]
        if hc == ">":
            i += 1
            break
        if hc == "\n":
            line += 1
            i += 1
            break
        buf.append(hc)
        i += 1
    _record_multiline("".join(buf), start_line, terms, found)
    return i, line


def named_cc(
    source: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
) -> list[tuple[int, str]]:
    """Each line of C/C++ `source` with a non-comment string literal,
    `#include <...>` header path, or identifier naming one of `pdks`
    (case-insensitively) or `packages`."""
    terms = _compiled_terms(pdks, packages)
    found: set[tuple[int, str]] = set()
    n = len(source)
    i = 0
    line = 1
    at_line_start = True
    while i < n:
        i, line = _cc_skip_splice(source, i, line)
        if i >= n:
            break
        ch = source[i]
        if ch == "\n":
            line += 1
            i += 1
            at_line_start = True
            continue
        if ch in (" ", "\t", "\r", "\f", "\v"):
            i += 1
            continue
        # Preprocessor `#include <...>` / `#include_next <...>`
        if ch == "#" and at_line_start:
            inc_res = _cc_scan_include_angle(source, i, line, terms, found)
            if inc_res is not None:
                i, line = inc_res
                at_line_start = False
                continue
            i += 1
            at_line_start = False
            continue
        # Line comment (supporting trailing `\` line continuations)
        if ch == "/":
            nxt_idx, nxt_line = _cc_skip_splice(source, i + 1, line)
            if nxt_idx < n and source[nxt_idx] == "/":
                i = nxt_idx + 1
                line = nxt_line
                while i < n:
                    i, line = _cc_skip_splice(source, i, line)
                    if i >= n:
                        break
                    if source[i] == "\n":
                        line += 1
                        i += 1
                        at_line_start = True
                        break
                    i += 1
                continue
            if nxt_idx < n and source[nxt_idx] == "*":
                i, line = _cc_skip_block_comment(source, nxt_idx + 1, nxt_line)
                continue
        at_line_start = False
        # String literal (plain or prefixed, normal or raw `R"d(...)d"`)
        prefix_hit = _cc_string_prefix_end(source, i)
        if prefix_hit is not None:
            quote_pos, is_raw = prefix_hit
            if is_raw:
                i, line = _cc_lex_raw_string(source, quote_pos, line, terms, found)
            else:
                i, line = _cc_lex_quoted_string(source, quote_pos, line, terms, found)
            continue
        # Character literal (plain or prefixed `u8'x'`, `u'x'`, `U'x'`, `L'x'`)
        char_quote = -1
        if ch == "'":
            char_quote = i
        else:
            for prefix in ("u8", "u", "U", "L"):
                if (
                    source.startswith(prefix, i)
                    and i + len(prefix) < n
                    and source[i + len(prefix)] == "'"
                ):
                    char_quote = i + len(prefix)
                    break
        if char_quote != -1:
            j = char_quote + 1
            while j < n:
                if source[j] == "\\" and j + 1 < n:
                    if source[j + 1] == "\n":
                        line += 1
                    j += 2
                    continue
                if source[j] == "'":
                    j += 1
                    break
                if source[j] == "\n":
                    line += 1
                    break
                j += 1
            i = j
            continue
        # Numbers (including C++14 digit separators like `1'000'000`)
        if ch.isdigit() or (ch == "." and i + 1 < n and source[i + 1].isdigit()):
            j = i + 1
            while j < n:
                nc = source[j]
                if nc.isalnum() or nc in ("_", "."):
                    j += 1
                elif nc == "'" and j + 1 < n and source[j + 1].isalnum():
                    j += 2
                elif (
                    nc in ("+", "-") and j > i and source[j - 1] in ("e", "E", "p", "P")
                ):
                    j += 1
                else:
                    break
            i = j
            continue
        # Identifier (also handles splice-split string prefixes like `u8\<nl>R"..."`)
        if _is_ident_start(ch):
            start_line = line
            ident_chars = [ch]
            j = i + 1
            while j < n:
                j, line = _cc_skip_splice(source, j, line)
                if j < n and _is_ident_continue(source[j]):
                    ident_chars.append(source[j])
                    j += 1
                else:
                    break
            ident = "".join(ident_chars)
            if j < n and source[j] == '"':
                if ident in _CC_RAW_STRING_PREFIXES:
                    i, line = _cc_lex_raw_string(source, j, line, terms, found)
                    continue
                if ident in _CC_STRING_PREFIXES:
                    i, line = _cc_lex_quoted_string(source, j, line, terms, found)
                    continue
            for term in _matched_terms(ident, terms):
                found.add((start_line, term))
            i = j
            continue
        i += 1
    return sorted(found)


# ---------------------------------------------------------------------------
# genrule command scanner
# ---------------------------------------------------------------------------


def named_cmd(
    command: str,
    pdks: Sequence[str],
    *,
    packages: Sequence[str] = (),
) -> list[tuple[int, str]]:
    """Each line of a genrule command string that names one of `pdks`
    (case-insensitively) or one of `packages`."""
    terms = _compiled_terms(pdks, packages)
    found: set[tuple[int, str]] = set()
    _record_multiline(command, 1, terms, found)
    return sorted(found)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument(
        "--descriptor",
        action="append",
        default=[],
        type=Path,
        help="a PDK's compiled descriptor, <pdk>.binpb, one for each PDK",
    )
    parser.add_argument(
        "--package",
        action="append",
        default=[],
        help="a PDK package prefix (such as a top-level package tree) to forbid",
    )
    parser.add_argument(
        "--rust-root",
        type=Path,
        default=None,
        help="crate root .rs file for #[cfg(test)]-aware Rust module traversal",
    )
    parser.add_argument(
        "--rust-data",
        action="append",
        default=[],
        type=Path,
        help="Rust compile_data file scanned when referenced by include!/include_str!/include_bytes!",
    )
    parser.add_argument(
        "--cmd",
        action="append",
        default=[],
        help="genrule command attribute to scan, formatted as <attr>:<command>",
    )
    parser.add_argument("--out", required=True, type=Path, help="written on a pass")
    parser.add_argument("sources", nargs="*", type=Path, help="source files to read")
    args = parser.parse_args(argv)
    if not args.sources and not args.cmd and args.rust_root is None:
        parser.error("at least one source, --rust-root, or --cmd is required")

    pdks = names(args.descriptor)
    found: list[str] = []

    rust_sources = [s for s in args.sources if s.suffix in RUST_EXTENSIONS]
    other_sources = [s for s in args.sources if s.suffix not in RUST_EXTENSIONS]

    if args.rust_root is not None:
        for path, line, pdk in named_rust_crate(
            args.rust_root,
            rust_sources,
            pdks,
            packages=args.package,
            compile_data=args.rust_data,
        ):
            found.append(f"{path}:{line}: names {pdk}")
    else:
        for source in rust_sources:
            for line, pdk in named_rust(
                source.read_text(encoding="utf-8"), pdks, packages=args.package
            ):
                found.append(f"{source}:{line}: names {pdk}")

    for source in other_sources:
        suffix = source.suffix
        text = source.read_text(encoding="utf-8")
        if suffix in PY_EXTENSIONS:
            hits = named(text, pdks, packages=args.package)
        elif suffix in JS_EXTENSIONS:
            hits = named_js(text, pdks, packages=args.package)
        elif suffix in CC_EXTENSIONS:
            hits = named_cc(text, pdks, packages=args.package)
        else:
            raise ValueError(f"{source}: unsupported source extension {suffix!r}")
        for line, pdk in hits:
            found.append(f"{source}:{line}: names {pdk}")

    for entry in args.cmd:
        attr_name, sep, command = entry.partition(":")
        if not sep:
            attr_name, command = "cmd", entry
        for line, pdk in named_cmd(command, pdks, packages=args.package):
            found.append(f"{attr_name}:{line}: names {pdk}")

    if found:
        print("\n".join(found), file=sys.stderr)
        print(WHERE, file=sys.stderr)
        return 1
    args.out.write_text("", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
