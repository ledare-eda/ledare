# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A spec of data (docs/bench_format.md) as a spec's class, which the
checks that read a spec's DC states and activities read as they read a
Python spec's, unchanged (decisions/specs.md, "The checks read a spec of
data's DC states and activities through a spec's class that Python makes
of it, ..."): the symmetry, electromigration, voltage and hot-carrier
checks, the others that read the electromigration check's pool, and the
children test.

The class derives from `Spec`, generic in the block's parameters' and
requirements' messages, which the files name; it declares each DC state as
`@operating_point` declares a method, typical or steered as the spec says,
each activity as `@activity` does, and the spec's reasons, `no_dc_state` as
`no_operating_point`, `no_activity` and `no_steering`, in its class
statement. Each hook's testbench is the runner's (ledare/spec/runner,
`spec_fixtures`), built by the extension `ledare.spec._hooks` at the
condition that a check gives, as the runner builds a measure's, and placed
around the instance's own block under test, as `Netlist.build` places it,
so that what that block carries beside its circuit, its places, units,
scale of the stress and schematic, is the instance's, as a Python spec's
hook builds its testbench (data_spec_test.py). The extension checks the files against the instance's block when a hook is
first built, as the runner's planning does. The class's tests are the
runner's, so it declares none.

A check's program imports a spec's class by its reference, `module:Class`,
so a spec of data's is `ledare.spec.data_spec:<path>`, `<path>` a file of
it, a `DataSpec` that `spec_data` writes (ledare/spec/runner/runner.bzl),
or the spec's hooks that `hooks_spec` writes of it, of the same class, by
its path in the runfiles or, in an action, in its execution root
(`found_of`): this module gives the class of each such "attribute"
(`__getattr__`), made once a process, so that no program changes to read a
spec of data. As a program,

    data_spec --bench=<path> --spec=<path> --descriptors=<path>
        --type=<name>=<path>... [--module=<name>=<module>]...
        --parameters-type=<full name> --requirements-type=<full name>
        --out=<path>

writes that file, with each type's module, where `--module` names it,
through which a sweep answers its calls in process (ledare/spec/data_run.py).
"""

from __future__ import annotations

import argparse
import functools
import importlib
import sys
import types
import weakref
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, cast

from google.protobuf import descriptor_pb2, message_factory, symbol_database
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.schematic.schematic import Block
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import Tran
from ledare.spec import _hooks, data_spec_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework.protocol import condition_proto
from ledare.spec.spec import Activity, Spec, activity, operating_point

# The module that a spec of data's class is of, as a plan's identity names
# it (ledare/spec/preparation.py, `_configuration`), and as a reference
# names it.
MODULE = "ledare.spec.data_spec"

# The file of a spec of data that a reference names, by its suffix.
_SUFFIX = ".binpb"


@dataclass(frozen=True)
class Files:
    """A spec of data and what reads it: the bench file and the spec file,
    by the paths that an error names; the descriptors of the block's
    messages and the condition's, a `FileDescriptorSet`; each measurement
    type's description, by the type's name; the full names of the block's
    parameters' and its use's requirements' messages, of the block's protos,
    whose generated modules its code carries; and the module that defines
    each type, by its name, where it is given, which a sweep imports."""

    bench: Path
    spec: Path
    descriptors: Path
    types: Mapping[str, Path]
    parameters_type: str
    requirements_type: str
    modules: Mapping[str, str] = field(default_factory=dict)


def bundled(files: Files) -> data_spec_pb2.DataSpec:
    """`files` in one message, read: each file's path and text, the
    descriptors' and the descriptions' bytes, the types by their names, each
    with its module. Raises ValueError for a module of no type."""
    unknown = sorted(set(files.modules) - set(files.types))
    if unknown:
        raise ValueError(f"a module is given of no type: {', '.join(unknown)}")
    found = data_spec_pb2.DataSpec(
        bench_path=str(files.bench),
        bench=files.bench.read_text(),
        spec_path=str(files.spec),
        spec=files.spec.read_text(),
        descriptors=files.descriptors.read_bytes(),
        parameters_type=files.parameters_type,
        requirements_type=files.requirements_type,
    )
    for name, path in sorted(files.types.items()):
        found.types.add(
            name=name,
            description=path.read_bytes(),
            module=files.modules.get(name, ""),
        )
    return found


# A descriptor set, a protoc's FileDescriptorSet. (descriptor_pb2 has no
# stubs, so the class comes from its descriptor, and what it holds is Any.)
_FILE_SET: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["FileDescriptorSet"]
)


def _names(prefix: str, messages: Sequence[Any]) -> list[str]:
    """The full names of `messages`, `DescriptorProto`s, and of those nested
    in them."""
    return [
        name
        for message in messages
        for name in [
            prefix + message.name,
            *_names(f"{prefix}{message.name}.", message.nested_type),
        ]
    ]


def _message(full_name: str, descriptors: bytes) -> type[Message]:
    """The message class of `full_name`, imported from the generated module
    of its proto file among `descriptors`, a `FileDescriptorSet`, as the
    block's code carries it (`blocks/ota/ota.proto`'s
    `blocks.ota.ota_pb2`), where nothing has imported it yet: a program
    that imports a spec of data's class, the requirements' tool among them,
    may import nothing of the block's code first. Raises ValueError where
    no file of `descriptors` defines it."""
    database = symbol_database.Default()
    try:
        found = database.GetSymbol(full_name)
    except KeyError:
        files = _FILE_SET.FromString(descriptors).file
        defining = [
            file.name
            for file in files
            if full_name
            in _names(f"{file.package}." if file.package else "", file.message_type)
        ]
        if not defining:
            raise ValueError(
                f"no message {full_name} is in the block's descriptors: a spec of "
                "data's parameters and requirements are messages of the block's "
                "protos"
            ) from None
        importlib.import_module(
            defining[0].removesuffix(".proto").replace("/", ".") + "_pb2"
        )
        found = database.GetSymbol(full_name)
    if not (isinstance(found, type) and issubclass(found, Message)):
        raise ValueError(f"{full_name} is no message")
    return found


def _placed(spec: Spec[Any, Any], fixture: bytes) -> Block:
    """The testbench that `fixture`, `ledare.sim.Fixture`'s bytes,
    holds, with `spec`'s block under test placed at each instance of its
    module, and at each copy in a driver's chain, a module whose every
    instance places one gate (ledare/spec/runner, `testbench`'s `driver`),
    the block under test or a child of it, `dut("X1")`, which the block's
    module places as an instance of a module of its own, as `Netlist.build`
    places a block: so that what the block, or its child, carries beside
    its circuit is the instance's own; of a module that two children place,
    one circuit, the first of them by its instance's name. Raises ValueError
    for an instance of another module, which a fixture of data can't
    place."""
    package = compile_pb2.Fixture.FromString(fixture).testbench
    modules = {module.name: module for module in package.modules}
    # The gates by their modules: the block's, and each child's, the first
    # by its name where two share one.
    gates: dict[str, Block] = {}
    for _, child in sorted(spec.dut.blocks.items()):
        gates.setdefault(child.name, child)
    gates[spec.dut.name] = spec.dut
    placed: dict[str, Block] = {}
    for instance in modules[package.top].netlist.instances:
        if instance.module == spec.dut.name:
            placed[instance.name] = spec.dut
            continue
        chain = modules.get(instance.module)
        copies = (
            chain.netlist.instances
            if chain is not None and chain.WhichOneof("body") == "netlist"
            else []
        )
        of = {copy.module for copy in copies}
        gate = gates.get(next(iter(of))) if len(of) == 1 else None
        if gate is None:
            raise ValueError(
                f"the testbench {package.top} places {instance.module}, neither "
                f"the block under test, {spec.dut.name}, nor a driver's chain of "
                "copies of it or of one child of it"
            )
        within = {instance.module, *(found.name for found in gate.package.modules)}
        placed[instance.name] = Block(
            circuit_pb2.Package(
                top=instance.module,
                modules=[module for module in package.modules if module.name in within],
            ),
            _blocks={copy.name: gate for copy in copies},
        )
    return Block(package, _blocks=placed)


def _condition_bytes(condition: Condition) -> bytes:
    return condition_proto(condition).SerializeToString(deterministic=True)


def made(found: data_spec_pb2.DataSpec) -> type[Spec[Any, Any]]:
    """The class of the spec of data that `found` holds, named for its spec
    file, `ota.spec`'s `ota`, of this module; refused, as a ValueError, for
    a spec file that doesn't read, its diagnostics at their places, and for
    a message that no file of the descriptors defines, and for a DC state and
    an activity of one name, which one class can't declare apart. A class
    statement's checks refuse what its hooks and reasons don't answer, as
    they refuse a Python spec's. Of a spec's hooks, which `hooks_spec`
    derived of a checked spec, an error at a place of their texts names the
    derived text and the source file, as its places are the derived
    text's."""
    bench_path, spec_path = (
        (
            f"{path} (its hooks' derived text)"
            for path in (found.bench_path, found.spec_path)
        )
        if found.hooks
        else (found.bench_path, found.spec_path)
    )
    states, switching, no_dc_state, no_activity, no_steering = _hooks.declarations(
        spec_path, found.spec
    )
    described = [(kind.name, kind.description) for kind in found.types]
    # Each instance's hooks, made when it first builds one: of its block
    # under test, its messages and its PDK.
    made_hooks: weakref.WeakKeyDictionary[Spec[Any, Any], _hooks.Hooks] = (
        weakref.WeakKeyDictionary()
    )

    def hooks(spec: Spec[Any, Any]) -> _hooks.Hooks:
        hooked = made_hooks.get(spec)
        if hooked is None:
            hooked = _hooks.Hooks(
                bench_path,
                found.bench,
                spec_path,
                found.spec,
                found.descriptors,
                described,
                found.parameters_type,
                found.requirements_type,
                spec.pdk.descriptor.SerializeToString(deterministic=True),
                spec.dut.package.SerializeToString(deterministic=True),
                spec.parameters.SerializeToString(deterministic=True),
                spec.requirements.SerializeToString(deterministic=True),
                # Its source schematic, which `schematic()` reads, an
                # extracted block's its schematic's.
                (spec.dut.schematic or spec.dut).package.SerializeToString(
                    deterministic=True
                ),
            )
            made_hooks[spec] = hooked
        return hooked

    def state(name: str) -> Callable[[Spec[Any, Any], Condition], Block]:
        def build(self: Spec[Any, Any], condition: Condition) -> Block:
            return _placed(
                self, hooks(self).testbench(name, _condition_bytes(condition))
            )

        return build

    def period(name: str) -> Callable[[Spec[Any, Any], Condition], Activity]:
        def build(self: Spec[Any, Any], condition: Condition) -> Activity:
            fixture, stop_s, step_s, max_step_s, period_s = hooks(self).activity(
                name, _condition_bytes(condition)
            )
            return Activity(
                _placed(self, fixture),
                Tran(step_s=step_s, stop_s=stop_s, max_step_s=max_step_s),
                period_s,
            )

        return build

    # The hooks are one namespace, a class's, as the checker holds them
    # (spec_format's structure): refused before anything is declared, so
    # that a state and an activity of one name can't leave one out unsaid.
    both = sorted(
        {state_name for state_name, _, _ in states}
        & {activity_name for activity_name, _ in switching}
    )
    if both:
        raise ValueError(
            f"{found.spec_path}: {', '.join(both)} is a DC state and an activity: "
            "name them apart"
        )
    name = Path(found.spec_path).stem
    namespace: dict[str, object] = {"__module__": MODULE, "__qualname__": name}
    for state_name, typical, steered in states:
        namespace[state_name] = operating_point(typical=typical, steered=steered)(
            state(state_name)
        )
    for activity_name, inputs in switching:
        namespace[activity_name] = activity(steered=tuple(inputs))(
            period(activity_name)
        )
    keywords = {
        keyword: reason
        for keyword, reason in (
            ("no_operating_point", no_dc_state),
            ("no_activity", no_activity),
            ("no_steering", no_steering),
        )
        if reason is not None
    }
    # `Spec[parameters, requirements]`, of messages that the files name:
    # what `parameters_type` and `requirements_type` read of its class.
    base = types.GenericAlias(
        Spec,
        (
            _message(found.parameters_type, found.descriptors),
            _message(found.requirements_type, found.descriptors),
        ),
    )
    made_class = types.new_class(
        name, (base,), keywords, lambda body: body.update(namespace)
    )
    _MADE[made_class] = found
    return cast(type[Spec[Any, Any]], made_class)


# The spec of data that each class that `made` made is of.
_MADE: weakref.WeakKeyDictionary[type, data_spec_pb2.DataSpec] = (
    weakref.WeakKeyDictionary()
)


def data_of(spec_class: type[Spec[Any, Any]]) -> data_spec_pb2.DataSpec | None:
    """The spec of data that `made` made `spec_class` of, as given it, which
    a program that plans a check's pool in process gives sign-off's
    planners, as a pool's action gives them its file
    (ledare/signoff/local_pool.py); None for a class that `made` didn't
    make."""
    return _MADE.get(spec_class)


def spec_class(files: Files) -> type[Spec[Any, Any]]:
    """The class of the spec of data that `files` hold (`made`)."""
    return made(bundled(files))


@functools.cache
def found_of(path: str) -> data_spec_pb2.DataSpec:
    """The spec of data in the file `path`, read once a process: by its path
    in the runfiles, as a test or a sweep has it; else in the working
    directory, an action's execution root, as an action has its input; or
    absolute. A program has the file as an input of its own, never in its
    code's runfiles (decisions/specs.md, "A spec of data reaches only the
    actions that read it, ...")."""
    found = Path(path)
    if not found.is_absolute():
        files = runfiles.Create()
        located = files.Rlocation(path) if files is not None else None
        if located is not None and Path(located).is_file():
            found = Path(located)
        elif not found.is_file():
            raise FileNotFoundError(
                f"{path} is no spec of data in the runfiles or the working directory"
            )
    return data_spec_pb2.DataSpec.FromString(found.read_bytes())


def file_of(reference: str) -> str | None:
    """The file of a spec of data that `reference`, a spec's `module:Class`,
    names, `ledare.spec.data_spec:<path>`; None where it names a Python
    spec's class."""
    module, _, path = reference.partition(":")
    return path if module == MODULE and path.endswith(_SUFFIX) else None


@functools.cache
def _referenced(path: str) -> type[Spec[Any, Any]]:
    """The class of the spec of data in the file `path`, by its path in the
    runfiles, or absolute, made once a process."""
    return made(found_of(path))


def __getattr__(name: str) -> type[Spec[Any, Any]]:
    """The class of the spec of data in the file `name`, a `DataSpec`, by its
    path in the runfiles: what a reference `ledare.spec.data_spec:<path>`
    names, which a check's program imports as a Python spec's class."""
    if not name.endswith(_SUFFIX):
        raise AttributeError(f"module {MODULE!r} has no attribute {name!r}")
    return _referenced(name)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--bench", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--type", action="append", default=[])
    parser.add_argument("--module", action="append", default=[])
    parser.add_argument("--parameters-type", required=True)
    parser.add_argument("--requirements-type", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    described: dict[str, Path] = {}
    for given in args.type:
        name, separator, path = given.partition("=")
        if not separator or name in described:
            parser.error(f"--type={given} isn't <name>=<path>, once")
        described[name] = Path(path)
    modules: dict[str, str] = {}
    for given in args.module:
        name, separator, module = given.partition("=")
        if not separator or name in modules:
            parser.error(f"--module={given} isn't <name>=<module>, once")
        modules[name] = module
    found = bundled(
        Files(
            bench=Path(args.bench),
            spec=Path(args.spec),
            descriptors=Path(args.descriptors),
            types=described,
            parameters_type=args.parameters_type,
            requirements_type=args.requirements_type,
            modules=modules,
        )
    )
    Path(args.out).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
