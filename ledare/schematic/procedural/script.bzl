# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The build of a block whose schematic is a file: a script,
`<block>.schi.star`, or a drawn schematic, `<block>.schi`.

`ledare_block(schematic = "<block>.schi.star", parameters_type = ...)`, or
`"<block>.schi"`, states it (ledare/ledare.bzl), the file's kind told by its
extension (`SCHEMATIC_KINDS`). This file holds what is the file's own: the
checks of the attributes that its BUILD file fails to load with
(`schematic_problems`), and of a block that names a file which another
block of its package names (`shared_module_problems`); the two actions that
write its circuit on a process, its front end's and the finish's
(`script_circuit_actions`); and the rule that writes the Python module of
its generator (`generated_module`) (proposals/done/procedural_schematics.md,
"Step 4 in detail"; proposals/done/schematic_format.md, "The build").
"""

load("//ledare:block_info.bzl", "LedareBlockInfo", "check_process")
load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:runfiles.bzl", _rlocationpath = "rlocationpath")

visibility(INTERNAL)

# The kinds of a schematic of a file, by its extension: what the BUILD
# file's errors call it (`noun`, and `what` with its article); its front end,
# the program that writes a variant's declarations of it, which takes the
# scripts' host's flags and exits as it does, so that the build's action and
# the generated module run either the same way; and that action's mnemonic
# and progress message. The finish is one for both
# (proposals/done/schematic_format.md, "The front end").
SCHEMATIC_KINDS = {
    ".schi": struct(
        noun = "drawn schematic",
        what = "a drawn schematic",
        front_end = Label("//ledare/schematic/format:schi_declarations"),
        mnemonic = "LedareSchiDeclarations",
        progress_message = "Reading the drawn schematic of %{label}",
    ),
    ".schi.star": struct(
        noun = "script",
        what = "a script",
        front_end = Label("//ledare/schematic/procedural:script_declarations"),
        mnemonic = "LedareScriptDeclarations",
        progress_message = "Evaluating the schematic script of %{label}",
    ),
}

# The finish, which makes the circuit of either kind's declarations.
FINISH = Label("//ledare/schematic/procedural:script_circuit")

def _schematic_basename(schematic):
    """The file's basename from a Bazel Label or label string, or None."""
    if type(schematic) == "Label":
        return schematic.name.rpartition("/")[2]
    if type(schematic) == "string":
        target = schematic.rpartition(":")[2]
        return target.rpartition("/")[2]
    return None

def schematic_kind(schematic):
    """The kind of a schematic file, by its extension.

    Args:
      schematic: The file's name, label string, or Label.

    Returns:
      Its extension that `SCHEMATIC_KINDS` knows, `.schi.star` or `.schi`,
      or None.
    """
    basename = _schematic_basename(schematic)
    if not basename:
        return None
    for extension in SCHEMATIC_KINDS:
        if basename.endswith(extension):
            return extension
    return None

def _misnamed(name, schematic):
    """Why a Starlark file's name of no kind of ours is no schematic.

    A script names its dialect, so that a reader, an editor or an agent
    knows which host runs it (decisions/schematics.md, "A schematic in code
    is a script, ..."): a bare `.star` says none, and `.stk.star` a
    procedural layout's.

    Args:
      name: The block's name.
      schematic: Its `schematic`, a file label of no kind of `SCHEMATIC_KINDS`.

    Returns:
      The problem, a sentence that names the attribute, or None for a name
      of no Starlark file.
    """
    basename = _schematic_basename(schematic)
    if not basename:
        return None
    text = str(schematic)
    if basename.endswith(".stk.star"):
        return "schematic: %s's schematic is %r, a procedural layout by its name, `.stk.star`, which is a block's `layout`; a schematic script is `<name>.schi.star`, as `schematic = \"%s.schi.star\"`" % (name, schematic, name)
    if basename.endswith(".star"):
        return "schematic: %s's schematic is %r, but a script names its dialect, so that a reader knows which host runs it: a schematic script is `<name>.schi.star`, as `schematic = \"%s\"`" % (name, schematic, text.removesuffix(".star") + ".schi.star")
    return None

def schematic_stem(schematic):
    """The name of the module that the build writes of a schematic file.

    Args:
      schematic: The file's name, label string, or Label, of an extension of
        `SCHEMATIC_KINDS`.

    Returns:
      The file's basename without its extension.
    """
    basename = _schematic_basename(schematic)
    extension = schematic_kind(basename) if basename else None
    if not extension:
        fail("schematic_stem: %r is no schematic file" % (schematic,))
    return basename.removesuffix(extension)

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

def schematic_problems(name, schematic, parameters_type, srcs):
    """What is wrong with how a block's BUILD states its schematic.

    A block's schematic is a file label with its parameters message's full
    name, `parameters_type`: a drawn schematic, `schematic = "<name>.schi"`,
    or a script, `schematic = "<name>.schi.star"`. The build writes the Python
    module of the file's generator, `<name>.py`, in the package, which holds
    the generator as `<name>`, so the basename stem is no keyword of Python's,
    nor a name that the module imports, `ScriptGenerator` or the parameters'
    class, which the generator would hide; and no file of the block's sources
    may have it.

    Args:
      name: The block's name.
      schematic: Its `schematic`, or None.
      parameters_type: Its `parameters_type`, or None.
      srcs: Its `srcs`.

    Returns:
      Each problem, a sentence that names the attribute; none where the
      attributes are well formed.
    """
    if not schematic:
        return ["schematic: %s names no schematic; state a drawn schematic, `schematic = \"%s.schi\"`, or a script, `schematic = \"%s.schi.star\"`" % (
            name,
            name,
            name,
        )]
    basename = _schematic_basename(schematic)
    misnamed = _misnamed(name, schematic) if basename != None and not schematic_kind(basename) else None
    if misnamed:
        return [misnamed]
    extension = schematic_kind(basename) if basename != None else None
    if not extension:
        return ["schematic: %s's schematic is %r, but a schematic of a file is a drawn schematic, `<name>.schi`, or a script, `<name>.schi.star`, as `schematic = \"%s.schi\"`" % (name, schematic, name)]
    problems = []
    kind = SCHEMATIC_KINDS[extension]
    stem = schematic_stem(schematic)
    if not _is_module_name(stem):
        problems.append("schematic: %s's %s is %r, whose name without `%s`, %r, is no module's name: a letter, then letters, digits and `_`" % (name, kind.noun, schematic, extension, stem))
    elif stem in _PYTHON_KEYWORDS:
        problems.append("schematic: %s's %s is %r, whose name without `%s`, %r, is a keyword of Python's, which can't name the module that the build writes of it, nor the generator in it" % (name, kind.noun, schematic, extension, stem))
    elif stem == "ScriptGenerator" or (type(parameters_type) == "string" and stem == parameters_type.rpartition(".")[2]):
        problems.append("schematic: %s's %s is %r, whose name without `%s`, %r, is a name that the module that the build writes of it imports, which the generator in it would hide: rename the %s" % (name, kind.noun, schematic, extension, stem, kind.noun))
    if not parameters_type:
        problems.append("parameters_type: %s's schematic is %s, %r, which names no class of its parameters: state their message's full name, as `parameters_type = \"<proto package>.<message>\"`" % (name, kind.what, schematic))
    elif type(parameters_type) != "string":
        problems.append("parameters_type: %s's parameters_type is a %s, not its parameters message's full name" % (name, type(parameters_type)))
    module = stem + ".py"
    if module in srcs:
        problems.append("srcs: %s names %s, but the build writes the module of the %s %s's generator under that name: rename the file" % (name, module, kind.noun, schematic))
    return problems

def shared_module_problems(name, schematic, parameters_type, children, found):
    """What is wrong with a block that shares a schematic file's module.

    A block shares the module where another block of its package that
    names the file made it. The module of a file's generator is the file's, `<stem>.py`, which its
    target `<stem>_schematic_module` writes: the first block of a package
    that names the file makes the target, and a later one finds it and
    depends on it, as two would both declare `<stem>.py`, which Bazel
    refuses. The module imports one class of parameters and one generator
    for each child, so the later block's `parameters_type` and `children`
    are the first's (proposals/done/schematic_format.md, "The build").

    Args:
      name: The later block's name.
      schematic: Its `schematic`, a file of `SCHEMATIC_KINDS`.
      parameters_type: Its `parameters_type`.
      children: Its `children`, each target as its label's text in the
        package, `//<package>:<name>`.
      found: Of the target that the package has of the file's module's
        name, `<stem>_schematic_module`, which `native.existing_rule`
        gives, a struct of its `name`; its `kind`; `first`, the block whose
        macro made it; `script`, its file's name in the package; its
        `parameters_type`; and its `children`, written as `children` is;
        or None where the package has no such target yet.

    Returns:
      Each problem, a sentence that names the attribute; none where the
      block may share the module, or where there is none to share.
    """
    if not found:
        return []
    if found.kind != "generated_module":
        return ["schematic: %s's %s, %r, makes its generator's module as `%s`, but the package has a target of that name already, a %s: rename it" % (
            name,
            SCHEMATIC_KINDS[schematic_kind(schematic)].noun,
            schematic,
            found.name,
            found.kind,
        )]
    if found.script != schematic:
        return ["schematic: %s names %r, and %s names %r, whose generators' modules would both be `%s.py`: rename one" % (
            name,
            schematic,
            found.first,
            found.script,
            schematic_stem(schematic),
        )]
    problems = []
    if found.parameters_type != parameters_type:
        problems.append("parameters_type: %s's is %r, but it shares %r with %s, whose is %r: the module of a file's generator imports one class of parameters, so blocks that share a file share their parameters_type" % (
            name,
            parameters_type,
            schematic,
            found.first,
            found.parameters_type,
        ))
    if found.children != children:
        problems.append("children: %s's are %s, but it shares %r with %s, whose are %s: the module of a file's generator imports one generator for each child, so blocks that share a file share their children" % (
            name,
            _children_text(children),
            schematic,
            found.first,
            _children_text(found.children),
        ))
    return problems

def _children_text(children):
    """`children`, a dict from a field to a label, as the errors write it."""
    if not children:
        return "none"
    return ", ".join(["`%s`: %s" % (field, label) for field, label in sorted(children.items())])

def script_circuit_actions(ctx, info, pdk, parameters, pdk_descriptor, front_ends, finish, circuit, images):
    """The two actions that write the circuit of a schematic file on `pdk`.

    Its front end's, the scripts' host for a script and `schi_declarations`
    for a drawn schematic (`SCHEMATIC_KINDS`), reads the file on the
    block's or variant's parameters in binary and its children's circuits,
    and writes its declarations, `name_<pdk>_declarations.binpb`; the
    finish's, `LedareScriptCircuit`, writes the circuit and the images of
    its nets from them, the file, the PDK's descriptor and the children's
    circuits (proposals/done/procedural_schematics.md, "The actions";
    proposals/done/schematic_format.md, "The build").

    Args:
      ctx: The context of `name_<pdk>_schematic_circuit`, whose name, without
        `_schematic_circuit`, names the declarations.
      info: The block's or variant's LedareBlockInfo, whose `script` is set.
      pdk: The process.
      parameters: The File of the parameters in binary on `pdk`
        (`name_<pdk>_parameters.binpb`).
      pdk_descriptor: The File of the PDK's descriptor in binary.
      front_ends: Dict from each extension of `SCHEMATIC_KINDS` to its
        front end's FilesToRunProvider.
      finish: The finish's FilesToRunProvider, `script_circuit`.
      circuit: The File of the circuit, a binary Package.
      images: The File of the images of its nets, a binary NetImages.

    Returns:
      A struct of `declarations` (the File of the declarations), `scene` (the
      File of the resolved `ledare.schematic.Scene` for `.schi` files, else
      None), and `symbol` (the File of the block's `ledare.schematic.Symbol`
      for both `.schi` and `.schi.star` files).
    """
    script = info.script
    extension = schematic_kind(script.file.basename)
    kind = SCHEMATIC_KINDS[extension]
    stem = ctx.label.name.removesuffix("_schematic_circuit")
    declarations = ctx.actions.declare_file(stem + "_declarations.binpb")
    children = []
    child_symbol_args = []
    child_symbol_files = []
    for field, child in sorted(info.children.items()):
        check_process(child.info, pdk)
        if pdk not in child.circuits:
            fail("%s: its child in `%s`, %s, gives no circuit on %s, which its %s reads" % (ctx.label, field, child.info.block, pdk, kind.noun))
        children.append((field, child.circuits[pdk]))
        if extension == ".schi" and pdk in child.symbols:
            child_symbol_args.append("--child-symbol=%s=%s" % (field, child.symbols[pdk].path))
            child_symbol_files.append(child.symbols[pdk])
    child_args = ["--child=%s=%s" % (field, file.path) for field, file in children]
    child_files = [file for _, file in children]
    scene = None
    symbol = ctx.actions.declare_file(stem + "_symbol.binpb")
    front_end_extra_args = ["--symbol=" + symbol.path]
    front_end_outputs = [declarations, symbol]
    if extension == ".schi":
        scene = ctx.actions.declare_file(stem + "_scene.binpb")
        front_end_extra_args = child_symbol_args + [
            "--scene=" + scene.path,
            "--symbol=" + symbol.path,
        ]
        front_end_outputs = [declarations, scene, symbol]
    ctx.actions.run(
        executable = front_ends[extension],
        arguments = [
            "--script=" + script.file.path,
            "--name=" + script.file.short_path,
            "--descriptors=" + script.descriptors.path,
            "--message=" + script.parameters_type,
            "--parameters=" + parameters.path,
        ] + child_args + ["--output=" + declarations.path] + front_end_extra_args,
        inputs = [script.file, script.descriptors, parameters] + child_files + child_symbol_files,
        outputs = front_end_outputs,
        mnemonic = kind.mnemonic,
        progress_message = kind.progress_message,
    )

    # `scene`, `symbol`, and child symbols are never inputs to `script_circuit`,
    # keeping the finish strictly circuit-only and independent of child symbols.
    # Editing `symbol(...)` still reruns the front end, `script_circuit` (which
    # reads `script.file` for diagnostics and `declarations` with its source
    # spans), and the generated Python module (which embeds `script.file`, so
    # Python layouts importing it rerun), while `circuit` and `images` stay
    # byte-identical so downstream actions depending only on the circuit or net
    # images keep their cache entries.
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
    return struct(
        declarations = declarations,
        scene = scene,
        symbol = symbol,
    )

def generator_package(label):
    """The package of `label` as a generator file states it.

    It is part of a generator's identity (ledare/block.py, `identity`), by
    which two blocks of one schematic file share a generator only where
    their packages are one: "//blocks/ota", or "@@<repository>//<package>"
    in another repository.

    Args:
      label: The Label of the target whose rule writes the file.

    Returns:
      The package's text.
    """
    if label.repo_name:
        return "@@%s//%s" % (label.repo_name, label.package)
    return "//" + label.package

def generator_file_action(ctx, out, script, descriptors, parameters_type, children, front_end, finish, writer):
    """The action that writes a generator file, `out`.

    A binary `ledare.SchematicGenerator` (ledare/block.proto), written by
    ledare/schematic/procedural/generator_file.py: the schematic file's
    text, its parameters' module and class, which the writer finds in the
    descriptor set, each child's generator, whole, read from its generator
    file, the package of `ctx`'s target, and the paths in the runfiles of
    the file's front end's program and the finish's. So it names no file,
    and the Python that reads it needs neither the schematic nor the
    descriptor set (docs/proposals/symbolic_block_macros.md, "The block's
    description").

    Args:
      ctx: The context of the rule that writes it, whose package the file
        states (`generator_package`).
      out: The File to write, declared.
      script: The File of the schematic file, of a kind of
        `SCHEMATIC_KINDS`.
      descriptors: The File of the descriptor set of the block's protos.
      parameters_type: The full name of the parameters message.
      children: Dict from a field of the parameters to the File of the
        generator of the child that fills it in.
      front_end: The File of the schematic file's front end's program, its
        kind's in `SCHEMATIC_KINDS`, whose path in the runfiles the file
        holds.
      finish: The File of the finish's program, alike.
      writer: The FilesToRunProvider of the writer, `generator_file`.
    """
    args = ctx.actions.args()
    args.add("--script=" + script.path)
    args.add("--name=" + script.short_path)
    args.add("--package=" + generator_package(ctx.label))
    args.add("--descriptors=" + descriptors.path)
    args.add("--message=" + parameters_type)
    for field, file in sorted(children.items()):
        args.add("--child=%s=%s" % (field, file.path))
    args.add("--host=" + _rlocationpath(ctx, front_end))
    args.add("--finish=" + _rlocationpath(ctx, finish))
    args.add("--output=" + out.path)
    ctx.actions.run(
        executable = writer,
        arguments = [args],
        inputs = [script, descriptors] + [file for _, file in sorted(children.items())],
        outputs = [out],
        mnemonic = "LedareGeneratorFile",
        progress_message = "Writing the generator of the schematic of %{label}",
    )

# The attributes of a rule that writes a generator file
# (`generator_file_action`): the finish's program and the writer. A rule
# names the front end of its schematic's kind itself.
GENERATOR_FILE_ATTRS = {
    "_finish": attr.label(
        default = FINISH,
        executable = True,
        cfg = "target",
    ),
    "_generator_writer": attr.label(
        default = "//ledare/schematic/procedural:generator_file",
        executable = True,
        cfg = "exec",
    ),
}

def _generator_file_impl(ctx):
    script = ctx.file.script
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    generator_file_action(
        ctx,
        out = out,
        script = script,
        descriptors = ctx.file.descriptors,
        parameters_type = ctx.attr.parameters_type,
        children = {field: target[LedareBlockInfo].generator for field, target in ctx.attr.children.items()},
        front_end = ctx.executable.host,
        finish = ctx.executable._finish,
        writer = ctx.executable._generator_writer,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

# A generator file, `<name>.binpb`, of a schematic file with no block, for
# a fixture of Ledare's whose test builds the file's schematic in its
# process (ledare/tests/schi_test). A block's rule writes its own
# (`_block` in ledare/ledare.bzl).
generator_file = rule(
    implementation = _generator_file_impl,
    attrs = dict(GENERATOR_FILE_ATTRS, **{
        # Dict from a field of the parameters to its child's target, a
        # block's `name`, whose generator file the file holds whole.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The descriptor set of the protos of the parameters.
        "descriptors": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The file's front end, its kind's in `SCHEMATIC_KINDS`, whose path
        # in the runfiles the file holds.
        "host": attr.label(
            mandatory = True,
            executable = True,
            cfg = "target",
        ),
        # The full name of the parameters message.
        "parameters_type": attr.string(mandatory = True),
        # The schematic file, a script or a drawn schematic.
        "script": attr.label(mandatory = True, allow_single_file = list(SCHEMATIC_KINDS)),
    }),
)

def legacy_generator(info):
    """A block's generator as the module that the build writes names it.

    "module:function" of `<stem>.py` in the package of the block whose code
    it is, `owner`, which the module of a parent's file imports its
    children's from, until the modules go
    (docs/proposals/symbolic_block_macros.md, step 1).

    Args:
      info: The child's LedareBlockInfo.

    Returns:
      Its generator's reference.
    """
    package = info.owner.removeprefix("//").partition(":")[0]
    stem = schematic_stem(info.script.file.basename)
    return package.replace("/", ".") + "." + stem + ":" + stem

def _generated_module_impl(ctx):
    script = ctx.file.script
    out = ctx.actions.declare_file(schematic_stem(script.basename) + ".py")
    args = ctx.actions.args()
    args.add("--script=" + script.path)
    args.add("--name=" + script.short_path)
    args.add("--descriptors=" + ctx.file.descriptors.path)
    args.add("--message=" + ctx.attr.parameters_type)
    for field, target in sorted(ctx.attr.children.items()):
        args.add("--child=%s=%s" % (field, legacy_generator(target[LedareBlockInfo])))
    args.add("--host=" + _rlocationpath(ctx, ctx.executable.host))
    args.add("--finish=" + _rlocationpath(ctx, ctx.executable.finish))
    args.add("--output=" + out.path)
    ctx.actions.run(
        executable = ctx.executable._writer,
        arguments = [args],
        inputs = [script, ctx.file.descriptors],
        outputs = [out],
        mnemonic = "LedareGeneratedModule",
        progress_message = "Writing the generator of the schematic file of %{label}",
    )
    return [DefaultInfo(files = depset([out]))]

# The Python module of a schematic file's generator, `<stem>.py` in the
# consuming block's package (for a local file, the file's own package), for
# the Python that imports one: the layout, bench and tests of each block that
# names the file (ledare/schematic/procedural/generated_module.py). The file's target,
# `<stem>_schematic_module`, which the first block of a package that names
# the file makes, and a later one depends on (`shared_module_problems`). It
# holds a `ScriptGenerator` of the file's text, its parameters' class, which
# the descriptor set names the Python module of, its children's generators,
# from their LedareBlockInfo, and the paths in the runfiles of its front
# end's program and the finish's.
generated_module = rule(
    implementation = _generated_module_impl,
    attrs = {
        # Dict from a field of the parameters to its child's target, a
        # block's `name`, whose generator the module imports.
        "children": attr.string_keyed_label_dict(providers = [LedareBlockInfo]),
        # The descriptor set of the block's protos,
        # `name_parameters_descriptors`.
        "descriptors": attr.label(mandatory = True, allow_single_file = [".binpb"]),
        # The finish's program, whose path in the runfiles the module holds;
        # the module's library carries it in its runfiles.
        "finish": attr.label(
            default = FINISH,
            executable = True,
            cfg = "target",
        ),
        # The file's front end, its kind's in `SCHEMATIC_KINDS`, whose path in
        # the runfiles the module holds; the module's library carries it in
        # its runfiles.
        "host": attr.label(
            mandatory = True,
            executable = True,
            cfg = "target",
        ),
        # The full name of the parameters message.
        "parameters_type": attr.string(mandatory = True),
        # The schematic file, a script or a drawn schematic.
        "script": attr.label(mandatory = True, allow_single_file = list(SCHEMATIC_KINDS)),
        "_writer": attr.label(
            default = "//ledare/schematic/procedural:generated_module",
            executable = True,
            cfg = "exec",
        ),
    },
)
