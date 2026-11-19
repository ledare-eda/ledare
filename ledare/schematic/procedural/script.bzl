"""The build of a block whose schematic is a script, `<block>.star`.

`ledare_block(schematic = "<block>.star", parameters_type = ...)` states it
(ledare/ledare.bzl). This file holds what is the script's own: the checks
of the attributes that its BUILD file fails to load with
(`schematic_problems`), the two actions that write its circuit on a process,
the host's and the finish's (`script_circuit_actions`), and the rule that
writes the Python module of its generator (`generated_module`)
(proposals/done/procedural_schematics.md, "Step 4 in detail").
"""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:users.bzl", "USERS")

visibility(USERS)

_LETTERS = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
_DIGITS = "0123456789"

# Python's keywords (`keyword.kwlist` of the build's interpreter, which
# generated_module_test holds this to), which can't name the module that
# the build writes of a script, nor the generator in it. Its soft keywords,
# `match`, `case` and `type`, can.
_PYTHON_KEYWORDS = [
    "False",
    "None",
    "True",
    "and",
    "as",
    "assert",
    "async",
    "await",
    "break",
    "class",
    "continue",
    "def",
    "del",
    "elif",
    "else",
    "except",
    "finally",
    "for",
    "from",
    "global",
    "if",
    "import",
    "in",
    "is",
    "lambda",
    "nonlocal",
    "not",
    "or",
    "pass",
    "raise",
    "return",
    "try",
    "while",
    "with",
    "yield",
]

def _is_module_name(name):
    """Whether `name` is a letter, then letters, digits and `_`."""
    if not name or name[0] not in _LETTERS.elems():
        return False
    for character in name.elems():
        if character not in _LETTERS.elems() and character not in _DIGITS.elems() and character != "_":
            return False
    return True

def schematic_problems(name, generator, schematic, parameters_type, srcs, layout_py_srcs):
    """What is wrong with how a block's BUILD states its schematic.

    A block's schematic is a script, `schematic = "<name>.star"` in its
    package, with its parameters message's full name, `parameters_type`;
    or Python's, `generator = "<module>:<function>"`, whose decorator names
    its class; never both. The build writes the Python module of a script's
    generator, `<name>.py`, in the package, which holds the generator as
    `<name>`, so the name is no keyword of Python's, nor a name that the
    module imports, `ScriptGenerator` or the parameters' class, which the
    generator would hide; and no file of the block's sources may have it.

    Args:
      name: The block's name.
      generator: Its `generator`, or None.
      schematic: Its `schematic`, or None.
      parameters_type: Its `parameters_type`, or None.
      srcs: Its `srcs`.
      layout_py_srcs: Its `layout_py_srcs`.

    Returns:
      Each problem, a sentence that names the attribute; none where the
      attributes are well formed.
    """
    if bool(generator) == bool(schematic):
        return ["generator and schematic: %s names %s; its schematic is a script, `schematic = \"%s.star\"`, or Python's, `generator = \"%s:%s\"`" % (
            name,
            "both" if generator else "neither",
            name,
            name,
            name,
        )]
    if generator:
        if parameters_type:
            return ["parameters_type: %s's schematic is Python's, `generator = %r`, whose decorator names its parameters' class; parameters_type is a script's alone" % (name, generator)]
        return []
    if type(schematic) != "string" or not schematic.endswith(".star") or ":" in schematic or "/" in schematic:
        return ["schematic: %s's schematic is %r, but a schematic in code is a script in the block's package, `<name>.star`, as `schematic = \"%s.star\"`" % (name, schematic, name)]
    problems = []
    stem = schematic.removesuffix(".star")
    if not _is_module_name(stem):
        problems.append("schematic: %s's script is %r, whose name without `.star`, %r, is no module's name: a letter, then letters, digits and `_`" % (name, schematic, stem))
    elif stem in _PYTHON_KEYWORDS:
        problems.append("schematic: %s's script is %r, whose name without `.star`, %r, is a keyword of Python's, which can't name the module that the build writes of it, nor the generator in it" % (name, schematic, stem))
    elif stem == "ScriptGenerator" or (type(parameters_type) == "string" and stem == parameters_type.rpartition(".")[2]):
        problems.append("schematic: %s's script is %r, whose name without `.star`, %r, is a name that the module that the build writes of it imports, which the generator in it would hide: rename the script" % (name, schematic, stem))
    if not parameters_type:
        problems.append("parameters_type: %s's schematic is a script, %r, which names no class of its parameters: state their message's full name, as `parameters_type = \"<proto package>.<message>\"`" % (name, schematic))
    elif type(parameters_type) != "string":
        problems.append("parameters_type: %s's parameters_type is a %s, not its parameters message's full name" % (name, type(parameters_type)))
    module = stem + ".py"
    for attribute, files in (("srcs", srcs), ("layout_py_srcs", layout_py_srcs)):
        if module in files:
            problems.append("%s: %s names %s, but the build writes the module of the script %s's generator under that name: rename the file" % (attribute, name, module, schematic))
    return problems

def script_circuit_actions(ctx, info, pdk, parameters, pdk_descriptor, host, finish, circuit, images):
    """The two actions that write a script's circuit on `pdk`.

    The host's, `LedareScriptDeclarations`, evaluates the script on the
    block's or variant's parameters in binary and its children's circuits,
    and writes its declarations, `name_<pdk>_declarations.binpb`; the
    finish's, `LedareScriptCircuit`, writes the circuit and the images of
    its nets from them, the script, the PDK's descriptor and the children's
    circuits (proposals/done/procedural_schematics.md, "The actions").

    Args:
      ctx: The context of `name_<pdk>_schematic_circuit`, whose name, without
        `_schematic_circuit`, names the declarations.
      info: The block's or variant's LedareBlockInfo, whose `script` is set.
      pdk: The process.
      parameters: The File of the parameters in binary on `pdk`
        (`name_<pdk>_parameters.binpb`).
      pdk_descriptor: The File of the PDK's descriptor in binary.
      host: The host's FilesToRunProvider, `script_declarations`.
      finish: The finish's FilesToRunProvider, `script_circuit`.
      circuit: The File of the circuit, a binary Package.
      images: The File of the images of its nets, a binary NetImages.

    Returns:
      The File of the declarations.
    """
    script = info.script
    declarations = ctx.actions.declare_file(ctx.label.name.removesuffix("_schematic_circuit") + "_declarations.binpb")
    children = []
    for field, child in sorted(info.children.items()):
        check_process(child, pdk)
        if pdk not in child.circuits:
            fail("%s: its child in `%s`, %s, gives no circuit on %s, which its script reads" % (ctx.label, field, child.block, pdk))
        children.append((field, child.circuits[pdk]))
    child_args = ["--child=%s=%s" % (field, file.path) for field, file in children]
    child_files = [file for _, file in children]
    ctx.actions.run(
        executable = host,
        arguments = [
            "--script=" + script.file.path,
            "--name=" + script.file.short_path,
            "--descriptors=" + script.descriptors.path,
            "--message=" + script.parameters_type,
            "--parameters=" + parameters.path,
        ] + child_args + ["--output=" + declarations.path],
        inputs = [script.file, script.descriptors, parameters] + child_files,
        outputs = [declarations],
        mnemonic = "LedareScriptDeclarations",
        progress_message = "Evaluating the schematic script of %{label}",
    )

    ctx.actions.run(
        executable = finish,
        arguments = [
            "--declarations=" + declarations.path,
            "--script=" + script.file.path,
            "--pdk-descriptor=" + pdk_descriptor.path,
        ] + child_args + [
            "--circuit=" + circuit.path,
            "--images=" + images.path,
        ],
        inputs = [declarations, script.file, pdk_descriptor] + child_files,
        outputs = [circuit, images],
        mnemonic = "LedareScriptCircuit",
        progress_message = "Finishing the schematic of %{label}",
    )
    return declarations

def _rlocationpath(ctx, file):
    """`file`'s path in the runfiles, as `$(rlocationpath)` gives it."""
    if file.short_path.startswith("../"):
        return file.short_path[len("../"):]
    return ctx.workspace_name + "/" + file.short_path

def _generated_module_impl(ctx):
    script = ctx.file.script
    out = ctx.actions.declare_file(script.basename.removesuffix(".star") + ".py")
    args = ctx.actions.args()
    args.add("--script=" + script.path)
    args.add("--name=" + script.short_path)
    args.add("--descriptors=" + ctx.file.descriptors.path)
    args.add("--message=" + ctx.attr.parameters_type)
    args.add("--block=" + ctx.attr.block)
    for field, target in sorted(ctx.attr.children.items()):
        args.add("--child=%s=%s" % (field, target[LedareBlockInfo].generator))
    args.add("--host=" + _rlocationpath(ctx, ctx.executable.host))
    args.add("--finish=" + _rlocationpath(ctx, ctx.executable.finish))
    args.add("--output=" + out.path)
    ctx.actions.run(
        executable = ctx.executable._writer,
        arguments = [args],
        inputs = [script, ctx.file.descriptors],
        outputs = [out],
        mnemonic = "LedareGeneratedModule",
        progress_message = "Writing the generator of the schematic script of %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

# The Python module of a script's generator, `<stem>.py` in the block's
# package, for the Python that imports one: the block's layout, bench and
# tests (ledare/schematic/procedural/generated_module.py). It holds a
# `ScriptGenerator` of the script's text, its parameters' class, which the
# descriptor set names the Python module of, its children's generators, from
# their LedareBlockInfo, and the paths in the runfiles of the host's program
# and the finish's.
generated_module = rule(
    implementation = _generated_module_impl,
    attrs = {
        # The block's label, which the module's docstring names.
        "block": attr.string(mandatory = True),
        # Dict from a field of the block's parameters to its child's target,
        # a block's `name`, whose generator the module imports.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The descriptor set of the block's protos,
        # `name_parameters_descriptors`.
        "descriptors": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The finish's program, whose path in the runfiles the module holds;
        # the module's library carries it in its runfiles.
        "finish": attr.label(
            default = "//ledare/schematic/procedural:script_circuit",
            executable = True,
            cfg = "target",
        ),
        # The host, whose path in the runfiles the module holds; the module's
        # library carries it in its runfiles.
        "host": attr.label(
            default = "//ledare/schematic/procedural:script_declarations",
            executable = True,
            cfg = "target",
        ),
        # The full name of the parameters message.
        "parameters_type": attr.string(mandatory = True),
        "script": attr.label(mandatory = True, allow_single_file = [".star"]),
        "_writer": attr.label(
            default = "//ledare/schematic/procedural:generated_module",
            executable = True,
            cfg = "exec",
        ),
    },
)
