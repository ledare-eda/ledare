"""The pictures in a block's Python source, and the source with each picture
rewritten in its kept form.

A picture is a module-level string constant that the module passes to
``parse``: directly, through ``stack``, or through a local name assigned from
such constants. The call's ``horizontal=`` and ``vertical=`` are its layer
defaults.
"""

from __future__ import annotations

import ast
import textwrap
from collections.abc import Iterable, Mapping
from dataclasses import dataclass

from ic.ledare.layout.routing.pictures.picture import Picture, PictureError, parse


@dataclass(frozen=True)
class Source:
    """One picture in a module: its constant's name, its text and its layer
    defaults."""

    name: str
    text: str
    horizontal: str = "m2"
    vertical: str = "m3"

    def parsed(self) -> Picture:
        return parse(self.text, horizontal=self.horizontal, vertical=self.vertical)

    def formatted(self) -> str:
        return self.parsed().formatted()

    @property
    def kept(self) -> bool:
        return self.formatted() == textwrap.dedent(self.text).strip("\n") + "\n"


def pictures(source: str) -> list[Source]:
    """The pictures a module's source defines, in the order it defines them."""
    tree = ast.parse(source)
    constants = {
        name: value.value
        for name, value in _assignments(tree)
        if isinstance(value, ast.Constant) and isinstance(value.value, str)
    }
    defaults: dict[str, tuple[str, str]] = {}
    for scope, call in _parse_calls(tree):
        text = call.args[0] if call.args else _argument(call, "text")
        if text is None:
            continue
        names = _resolve(text, scope, constants)
        if not names:
            continue
        layers = (_keyword(call, "horizontal", "m2"), _keyword(call, "vertical", "m3"))
        for name in names:
            if defaults.setdefault(name, layers) != layers:
                raise PictureError(f"{name} is parsed with two sets of layer defaults")
    return [
        Source(name, text, *defaults[name])
        for name, text in constants.items()
        if name in defaults
    ]


def rewritten(source: str, texts: Mapping[str, str]) -> str:
    """``source`` with each named picture's literal replaced by its text."""
    tree = ast.parse(source)
    lines = source.splitlines(keepends=True)
    offsets = [0]
    for line in lines:
        offsets.append(offsets[-1] + len(line))

    def at(line: int, byte: int) -> int:
        # ast counts columns in UTF-8 bytes; the source is indexed by character.
        text = lines[line - 1].encode("utf-8")[:byte].decode("utf-8")
        return offsets[line - 1] + len(text)

    edits: list[tuple[int, int, str]] = []
    for name, value in _assignments(tree):
        if name not in texts:
            continue
        assert value.end_lineno is not None and value.end_col_offset is not None
        start = at(value.lineno, value.col_offset)
        end = at(value.end_lineno, value.end_col_offset)
        edits.append((start, end, '"""\n' + texts[name] + '"""'))
    for start, end, text in sorted(edits, reverse=True):
        source = source[:start] + text + source[end:]
    return source


def _assignments(tree: ast.Module) -> Iterable[tuple[str, ast.expr]]:
    """Module-level assignments to one name, annotated or not."""
    for node in tree.body:
        if (
            isinstance(node, ast.Assign)
            and len(node.targets) == 1
            and isinstance(node.targets[0], ast.Name)
        ):
            yield node.targets[0].id, node.value
        elif (
            isinstance(node, ast.AnnAssign)
            and isinstance(node.target, ast.Name)
            and node.value is not None
        ):
            yield node.target.id, node.value


def _parse_calls(
    tree: ast.Module,
) -> Iterable[tuple[Mapping[str, list[ast.expr]], ast.Call]]:
    """Each call of ``parse``, with the local assignments of its function."""
    scopes: list[tuple[ast.AST, Mapping[str, list[ast.expr]]]] = [(tree, {})]
    for node in ast.walk(tree):
        if isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef):
            assigned: dict[str, list[ast.expr]] = {}
            for inner in ast.walk(node):
                if isinstance(inner, ast.Assign):
                    for target in inner.targets:
                        if isinstance(target, ast.Name):
                            assigned.setdefault(target.id, []).append(inner.value)
            scopes.append((node, assigned))
    seen: set[int] = set()
    for owner, local in reversed(scopes):
        for node in ast.walk(owner):
            if id(node) in seen or not isinstance(node, ast.Call):
                continue
            seen.add(id(node))
            if _called(node) == "parse":
                yield local, node


def _resolve(
    expr: ast.expr,
    local: Mapping[str, list[ast.expr]],
    constants: Mapping[str, str],
    depth: int = 0,
) -> set[str]:
    """The module constants an argument of ``parse`` can be."""
    if depth > 8:
        return set()
    if isinstance(expr, ast.Name):
        if expr.id in local:
            return {
                name
                for value in local[expr.id]
                for name in _resolve(value, local, constants, depth + 1)
            }
        return {expr.id} if expr.id in constants else set()
    if isinstance(expr, ast.IfExp):
        return _resolve(expr.body, local, constants, depth + 1) | _resolve(
            expr.orelse, local, constants, depth + 1
        )
    if isinstance(expr, ast.Call) and _called(expr) == "stack":
        return {
            name
            for arg in expr.args
            for name in _resolve(arg, local, constants, depth + 1)
        }
    return set()


def _called(call: ast.Call) -> str | None:
    """The pictures function a call makes: `parse(...)` or
    `pictures.parse(...)`, not another module's `parse`."""
    if isinstance(call.func, ast.Name):
        return call.func.id
    if (
        isinstance(call.func, ast.Attribute)
        and isinstance(call.func.value, ast.Name)
        and call.func.value.id == "pictures"
    ):
        return call.func.attr
    return None


def _argument(call: ast.Call, name: str) -> ast.expr | None:
    return next((k.value for k in call.keywords if k.arg == name), None)


def _keyword(call: ast.Call, name: str, default: str) -> str:
    """A layer default the call gives as a string literal; anything else
    can't be read from the source, and guessing would rewrite runs."""
    if any(k.arg is None for k in call.keywords):
        raise PictureError(
            f"line {call.lineno}: parse(**...) hides its layer defaults; "
            "pass horizontal= and vertical= as strings"
        )
    value = _argument(call, name)
    if value is None:
        return default
    if isinstance(value, ast.Constant) and isinstance(value.value, str):
        return value.value
    raise PictureError(
        f"line {call.lineno}: {name}= isn't a string literal, so the picture's "
        "layer defaults can't be read"
    )
