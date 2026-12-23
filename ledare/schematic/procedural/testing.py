# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""In-process `.schi.star` schematic builders for test fixtures and unit tests.

`schematic_script` and `build_script` evaluate Starlark schematic scripts
through Ledare's Rust host (`procedural_schematic`) and finish
(`procedural_finish`) via a test-only PyO3 extension (`_script_testing`),
without spawning subprocesses or writing temporary files.

Use `schematic_script` to define a reusable `Generator[P]`:

    # Static script (defaults to NoParameters):
    pair = schematic_script(
        "pair",
        \"\"\"
        ports([inp("a"), out("b"), ground("vss")])
        nmos("M1", "core", d = net("b"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
        \"\"\",
    )

    # Template function when a fixture reads PDK figures (such as min_length_nm):
    @schematic_script(parameters=CaseParameters)
    def stage(p: CaseParameters, pdk: Pdk) -> str:
        l = pdk.device_class("core").min_length_nm
        return f\"\"\"
        ports([inp("inp"), out("out"), ground("vss")])
        nmos("MN", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 2000, l = {l})
        \"\"\"

Use `build_script` to build a single `Block` directly inside a unit test:

    block = build_script(
        "amp",
        \"\"\"
        ports([inp("inp"), out("out"), ground("vss")])
        nmos("M1", "core", d = net("out"), g = net("inp"), s = net("vss"), b = net("vss"), w = 1000, l = 180)
        \"\"\",
        pdk,
    )
"""

from __future__ import annotations

import dataclasses
import functools
import re
import textwrap
from collections.abc import Callable, Mapping
from typing import Any, overload

from google.protobuf.message import Message

from ledare import parameters as parameters_lib
from ledare.circuit import circuit_pb2
from ledare.descriptor_set import descriptor_set
from ledare.parameters_pb2 import NoParameters
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EffectiveIntent, describe
from ledare.schematic.procedural import _script_testing, declarations_pb2
from ledare.schematic.procedural.script import ScriptError
from ledare.schematic.schematic import Block, Generator, P, SchematicError

_MODULE_NAME = re.compile(r"[A-Za-z][A-Za-z0-9_]*")
ChildSource = Generator[Any] | Callable[[Any, Pdk], Block]


@functools.cache
def _descriptors(parameters_type: type[Message]) -> tuple[bytes, str]:
    """Cached `(FileDescriptorSet bytes, full_name)` for `parameters_type`."""
    message = parameters_type.DESCRIPTOR
    assert message is not None
    return descriptor_set(message), message.full_name


def _dedent(text: str) -> str:
    """Normalizes an inline triple-quoted `.schi.star` script."""
    return textwrap.dedent(text).removeprefix("\n")


def _script_path(name: str, script: str | None) -> str:
    """The `.schi.star` path passed to the host, validated against `name`
    exactly as `procedural_schematic::Inputs::new` reads it."""
    if not _MODULE_NAME.fullmatch(name):
        raise ValueError(
            f"{name!r} is no module name: a letter, then letters, digits and `_`"
        )
    expected = f"{name}.schi.star"
    if script is None:
        return expected
    if script.rsplit("/", 1)[-1] != expected:
        raise ValueError(
            f"script path {script!r} must end with {expected!r} to match name {name!r}"
        )
    return script


def _sources(
    expanded: declarations_pb2.IntentSources,
) -> tuple[EffectiveIntent, ...]:
    """Each intent as the finish expanded it, described with its source."""
    return tuple(
        dataclasses.replace(item, sources=(sourced.source,))
        for sourced in expanded.intents
        for item in describe(sourced.intent)
    )


def _evaluate(
    script: str,
    text: str,
    parameters: Message,
    pdk: Pdk,
    children: Mapping[str, Block],
) -> Block:
    """Evaluates `text` in-process through `_script_testing` and builds a `Block`."""
    descriptors, full_name = _descriptors(type(parameters))
    serialized_children = [
        (field, block.package.SerializeToString(deterministic=True))
        for field, block in sorted(children.items())
    ]
    try:
        package_bytes, sources_bytes, instances, bindings_bytes = _script_testing.build(
            script,
            text,
            descriptors,
            full_name,
            parameters.SerializeToString(deterministic=True),
            pdk.descriptor.SerializeToString(deterministic=True),
            serialized_children,
        )
    except ValueError as error:
        raise ScriptError(str(error)) from None
    package = circuit_pb2.Package.FromString(package_bytes)
    expanded = declarations_pb2.IntentSources.FromString(sources_bytes)
    bindings = declarations_pb2.SchematicBindings.FromString(bindings_bytes)
    return Block(
        package,
        _blocks={instance: children[field] for instance, field in instances},
        _child_fields={ib.name: ib.child_field for ib in bindings.instances},
        _no_connect_ports=frozenset(pb.name for pb in bindings.ports if pb.no_connect),
        _open_ports={
            ib.name: tuple((op.port, op.net) for op in ib.open_ports)
            for ib in bindings.instances
            if ib.open_ports
        },
        _intent_sources=_sources(expanded),
    )


def _resolve_child(
    parameters: Message,
    field: str,
    child_source: ChildSource,
    pdk: Pdk,
) -> Block:
    """Builds child `field` from `parameters`.

    A `Generator` reads `getattr(parameters, field)` when `parameters` has that
    field; otherwise it receives `parameters` directly when its parameter type
    matches `type(parameters)` (a wrapper parent), or `NoParameters()` when it
    takes `NoParameters`. Any other callable is invoked as `(parameters, pdk)`.
    """
    if not isinstance(child_source, Generator):
        return child_source(parameters, pdk)
    descriptor = parameters.DESCRIPTOR
    assert descriptor is not None
    if field in descriptor.fields_by_name:
        return child_source(getattr(parameters, field), pdk)
    if child_source.parameters_type is type(parameters):
        return child_source(parameters, pdk)
    if child_source.parameters_type is NoParameters:
        return child_source(NoParameters(), pdk)
    raise SchematicError(
        f"parameters type {type(parameters).__name__} has no field {field!r} "
        f"for child {child_source.name!r}"
    )


def _check_parameters(name: str, params: Message) -> None:
    """Checks required fields and parameter ranges on `params`."""
    missing: list[str] = getattr(params, "FindInitializationErrors")()
    if missing:
        raise SchematicError(
            f"{name}: required parameters are not set: {', '.join(missing)}"
        )
    outside = parameters_lib.outside_ranges(params)
    if outside:
        raise SchematicError(f"{name}: {'; '.join(outside)}")


def build_script(
    name: str,
    text: str,
    pdk: Pdk,
    *,
    parameters: Message | None = None,
    children: Mapping[str, Block] | None = None,
    script: str | None = None,
) -> Block:
    """Builds a single `Block` from an inline `.schi.star` script on `pdk`.

    `text` is dedented automatically so triple-quoted scripts can be indented
    with their surrounding test code. `children` maps `child("<field>")` names
    directly to pre-built child `Block`s.
    """
    params: Message = NoParameters() if parameters is None else parameters
    _check_parameters(name, params)
    return _evaluate(
        _script_path(name, script),
        _dedent(text),
        params,
        pdk,
        {} if children is None else children,
    )


@overload
def schematic_script(
    name: str,
    text: str,
    *,
    children: Mapping[str, ChildSource] | None = None,
    module: str | None = None,
    script: str | None = None,
) -> Generator[NoParameters]: ...


@overload
def schematic_script(
    name: str,
    text: str,
    *,
    parameters: type[P],
    children: Mapping[str, ChildSource] | None = None,
    module: str | None = None,
    script: str | None = None,
) -> Generator[P]: ...


@overload
def schematic_script(
    *,
    parameters: type[P],
    children: Mapping[str, ChildSource] | None = None,
    name: str | None = None,
    script: str | None = None,
) -> Callable[[Callable[[P, Pdk], str]], Generator[P]]: ...


@overload
def schematic_script(
    *,
    children: Mapping[str, ChildSource] | None = None,
    name: str | None = None,
    script: str | None = None,
) -> Callable[[Callable[[NoParameters, Pdk], str]], Generator[NoParameters]]: ...


@overload
def schematic_script(
    name: Callable[[NoParameters, Pdk], str],
    /,
) -> Generator[NoParameters]: ...


def schematic_script(
    name: str | Callable[[Any, Pdk], str] | None = None,
    text: str | None = None,
    *,
    parameters: type[Any] = NoParameters,
    children: Mapping[str, ChildSource] | None = None,
    module: str | None = None,
    script: str | None = None,
) -> Any:
    """Declares a `Generator[P]` backed by a `.schi.star` script in-process.

    Supports two forms:
    - Direct call: `schematic_script("name", text, parameters=..., children=...)`
      where `text` is a static `.schi.star` script string.
    - Decorator: `@schematic_script(parameters=..., children=...)` (or bare
      `@schematic_script` for `NoParameters`) on `def fn(p: P, pdk: Pdk) -> str`
      returning `.schi.star` source, for fixtures that read PDK figures.

    Leading indentation and a single opening newline are stripped via
    `textwrap.dedent`. Results are cached by `Generator`.
    """
    child_map: Mapping[str, ChildSource] = {} if children is None else dict(children)

    def make_generator(
        block_name: str,
        source: Callable[[Any, Pdk], str],
        params_type: type[Any],
        mod: str | None,
    ) -> Generator[Any]:
        path = _script_path(block_name, script)

        def build(params: Any, pdk: Pdk) -> Block:
            built_children = {
                field: _resolve_child(params, field, child_source, pdk)
                for field, child_source in sorted(child_map.items())
            }
            return _evaluate(path, source(params, pdk), params, pdk, built_children)

        return Generator(block_name, params_type, build, mod)

    if name is not None and not isinstance(name, str):
        if text is not None:
            raise TypeError("schematic_script takes either (name, text) or a function")
        fn = name
        block_name = getattr(fn, "__name__", None)
        if not isinstance(block_name, str):
            raise TypeError(f"{fn!r} has no name")
        return make_generator(
            block_name, lambda p, pdk: _dedent(fn(p, pdk)), parameters, fn.__module__
        )

    if text is not None:
        if not isinstance(name, str):
            raise TypeError("schematic_script requires a string name with text")
        static_text = _dedent(text)
        return make_generator(name, lambda _p, _pdk: static_text, parameters, module)

    explicit_name = name

    def decorator(fn: Callable[[Any, Pdk], str]) -> Generator[Any]:
        block_name = (
            explicit_name
            if explicit_name is not None
            else getattr(fn, "__name__", None)
        )
        if not isinstance(block_name, str):
            raise TypeError(f"{fn!r} has no name")
        return make_generator(
            block_name, lambda p, pdk: _dedent(fn(p, pdk)), parameters, fn.__module__
        )

    return decorator
