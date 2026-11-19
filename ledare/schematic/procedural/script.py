"""The generator of a schematic script, for the Python that builds a block's
schematic through a `Generator`: its layout, its bench and tests.

`ScriptGenerator` builds a block as the build's two actions do, in its
process: it builds each child through the child's generator, runs the
host, `script_declarations`, on the script, the parameters and the
children's circuits, from the runfiles, and finishes the declarations
that it writes (finish.py) on the PDK (proposals/procedural_schematics.md,
"The generator of a script"). The host is Ledare's, a deterministic
function of its input, as the drawing parser is (drawing.py).
"""

from __future__ import annotations

import functools
import subprocess
import tempfile
from collections.abc import Mapping
from pathlib import Path, PurePosixPath
from typing import Any

from python.runfiles import runfiles

from ledare.descriptor_set import descriptor_set
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.procedural.finish import ScriptError, finish
from ledare.schematic.schematic import Block, Generator, P


@functools.cache
def _located(path: str) -> str:
    """`path`, a path in the runfiles, where it is."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise RuntimeError(f"cannot find {path} in the runfiles")
    return located


class ScriptGenerator(Generator[P]):
    """The generator of the schematic script `script`, whose text is
    `text`: a `Generator`, cached and checked as any, whose `module` is
    `module`, by which a parent's children test tells the block's own code
    from another's. `children` is the generator of each field of the
    parameters that the block's BUILD names as a child, and `host` the
    host's path in the runfiles,
    `_main/ledare/schematic/procedural/script_declarations`.

    Building a block raises ScriptError for the script's errors, the
    host's or the finish's, each at its place in the script, and
    RuntimeError where the host can't read its inputs."""

    def __init__(
        self,
        name: str,
        parameters_type: type[P],
        *,
        module: str,
        script: str,
        text: str,
        children: Mapping[str, Generator[Any]],
        host: str,
    ) -> None:
        super().__init__(name, parameters_type, self._build_script, module)
        # The path that the script's places name, "blocks/cdac/cdac.star".
        self.script = script
        self.text = text
        self.children: Mapping[str, Generator[Any]] = dict(children)
        self.host = host

    def _build_script(self, parameters: P, pdk: Pdk) -> Block:
        """The block of the script at `parameters` on `pdk`."""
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
            arguments = [
                _located(self.host),
                f"--script={script}",
                f"--name={self.script}",
                f"--descriptors={descriptors}",
                f"--message={message.full_name}",
                f"--parameters={values}",
            ]
            for field, block in children.items():
                path = directory / f"child_{field}.binpb"
                path.write_bytes(block.package.SerializeToString(deterministic=True))
                arguments.append(f"--child={field}={path}")
            output = directory / "declarations.binpb"
            arguments.append(f"--output={output}")
            completed = subprocess.run(arguments, capture_output=True, check=False)
            if completed.returncode == 1:
                raise ScriptError(
                    completed.stdout.decode("utf-8", errors="replace").removesuffix(
                        "\n"
                    )
                )
            if completed.returncode != 0:
                raise RuntimeError(
                    f"script_declarations failed on {self.script} "
                    f"({completed.returncode}): "
                    + completed.stderr.decode("utf-8", errors="replace")
                )
            declarations = declarations_pb2.Declarations.FromString(output.read_bytes())
        return finish(declarations, self.text, pdk, children)
