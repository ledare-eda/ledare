# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The generator of a schematic file, a script or a drawn schematic, for the
Python that builds a block's schematic through a `Generator`: its layout,
its bench and tests.

`ScriptGenerator` builds a block as the build's two actions do, by the same
programs, run in its process from the runfiles: it builds each child
through the child's generator, runs the file's front end, the scripts'
host, `script_declarations`, or a drawn schematic's, `schi_declarations`,
which takes the host's flags, on the file, the parameters and the
children's circuits, and then the finish, `script_circuit`, on the
declarations that it writes, the PDK's descriptor and the children's
circuits (proposals/done/procedural_schematics.md, "The switch";
proposals/done/schematic_format.md, "The build"). They are Ledare's programs,
deterministic functions of their inputs.
"""

from __future__ import annotations

import dataclasses
import functools
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path, PurePosixPath
from typing import Any

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.descriptor_set import descriptor_set
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import EffectiveIntent, describe
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.schematic import Block, Generator, P, SchematicError


class ScriptError(SchematicError):
    """An error of a schematic file, rendered at its place in the file as
    its front end renders its own: what its front end found, or what the
    finish found of a declaration or of the module."""


@functools.cache
def _located(path: str) -> str:
    """`path`, a path in the runfiles, where it is."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise RuntimeError(f"cannot find {path} in the runfiles")
    return located


def _run(program: str, arguments: Sequence[str], script: str) -> None:
    """Runs the program at `program`, a path in the runfiles, on
    `arguments`. Raises ScriptError with what it printed where it exits 1,
    on the file's errors, and RuntimeError with its stderr where it exits
    otherwise but 0, on inputs that don't read."""
    completed = subprocess.run(
        [_located(program), *arguments], capture_output=True, check=False
    )
    if completed.returncode == 1:
        raise ScriptError(
            completed.stdout.decode("utf-8", errors="replace").removesuffix("\n")
        )
    if completed.returncode != 0:
        raise RuntimeError(
            f"{PurePosixPath(program).name} failed on {script} "
            f"({completed.returncode}): "
            + completed.stderr.decode("utf-8", errors="replace")
        )


class ScriptGenerator(Generator[P]):
    """The generator of the schematic file `script`, a script or a drawn
    schematic, whose text is `text`: a `Generator`, cached and checked as
    any, whose `module` is `module`, by which a parent's children test
    tells the block's own code from another's, or None for one of a
    block's generator file, which no module defines (ledare/block.py). `children` is the generator
    of each field of the parameters that the block's BUILD names as a
    child; `host` and `finish` the paths in the runfiles of the file's
    front end's program, `script_declarations` or `schi_declarations`,
    and the finish program, `script_circuit`.

    Building a block raises ScriptError for the file's errors, its front
    end's or the finish's, each at its place in the file, and RuntimeError
    where either program can't read its inputs."""

    def __init__(
        self,
        name: str,
        parameters_type: type[P],
        *,
        module: str | None,
        script: str,
        text: str,
        children: Mapping[str, Generator[Any]],
        host: str,
        finish: str,
    ) -> None:
        super().__init__(name, parameters_type, self._build_script, module)
        # The path that the file's places name, "blocks/cdac/cdac.schi.star".
        self.script = script
        self.text = text
        self.children: Mapping[str, Generator[Any]] = dict(children)
        self.host = host
        self.finish = finish

    @property
    def reference(self) -> str:
        """How a message names the generator: its schematic file's path,
        "blocks/cdac/cdac.schi.star"."""
        return self.script

    def _build_script(self, parameters: P, pdk: Pdk) -> Block:
        """The block of the file at `parameters` on `pdk`: the package
        that the finish writes, each instance's child the block that its
        field's generator built, and each intent's source as the finish
        expanded it."""
        children = {
            field: generator(getattr(parameters, field), pdk)
            for field, generator in sorted(self.children.items())
        }
        message = self.parameters_type.DESCRIPTOR
        assert message is not None
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            script = directory / PurePosixPath(self.script).name
            script.write_text(self.text, encoding="utf-8")
            descriptors = directory / "descriptors.binpb"
            descriptors.write_bytes(descriptor_set(message))
            values = directory / "parameters.binpb"
            values.write_bytes(parameters.SerializeToString(deterministic=True))
            given: list[str] = []
            for field, block in children.items():
                path = directory / f"child_{field}.binpb"
                path.write_bytes(block.package.SerializeToString(deterministic=True))
                given.append(f"--child={field}={path}")
            declared = directory / "declarations.binpb"
            _run(
                self.host,
                [
                    f"--script={script}",
                    f"--name={self.script}",
                    f"--descriptors={descriptors}",
                    f"--message={message.full_name}",
                    f"--parameters={values}",
                    *given,
                    f"--output={declared}",
                ],
                self.script,
            )
            descriptor = directory / "pdk.binpb"
            descriptor.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
            circuit = directory / "circuit.binpb"
            sources = directory / "sources.binpb"
            bindings_path = directory / "bindings.binpb"
            _run(
                self.finish,
                [
                    f"--declarations={declared}",
                    f"--script={script}",
                    f"--pdk-descriptor={descriptor}",
                    *given,
                    f"--circuit={circuit}",
                    f"--images={directory / 'images.binpb'}",
                    f"--sources={sources}",
                    f"--bindings={bindings_path}",
                ],
                self.script,
            )
            declarations = declarations_pb2.Declarations.FromString(
                declared.read_bytes()
            )
            package = circuit_pb2.Package.FromString(circuit.read_bytes())
            expanded = declarations_pb2.IntentSources.FromString(sources.read_bytes())
            bindings = declarations_pb2.SchematicBindings.FromString(
                bindings_path.read_bytes()
            )
        return Block(
            package,
            _blocks={
                part.name: children[part.instance.child]
                for part in declarations.parts
                if part.WhichOneof("part") == "instance"
            },
            _child_fields={ib.name: ib.child_field for ib in bindings.instances},
            _no_connect_ports=frozenset(
                pb.name for pb in bindings.ports if pb.no_connect
            ),
            _open_ports={
                ib.name: tuple((op.port, op.net) for op in ib.open_ports)
                for ib in bindings.instances
                if ib.open_ports
            },
            _intent_sources=_sources(expanded),
        )


def _sources(
    expanded: declarations_pb2.IntentSources,
) -> tuple[EffectiveIntent, ...]:
    """Each intent as the finish expanded it, described with its source, as
    `Netlist.add_intents` gives a block its intents' sources."""
    return tuple(
        dataclasses.replace(item, sources=(sourced.source,))
        for sourced in expanded.intents
        for item in describe(sourced.intent)
    )
