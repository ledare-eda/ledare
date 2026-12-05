# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""DRC deck configuration bundling and binary DRC report build actions."""

DrcConfigInfo = provider(
    doc = "A PDK's DRC deck configuration and the files its decks read.",
    fields = {
        "decks": "Compiled `drc.Decks` binary proto File (`--config`).",
        "output_kinds": "Compiled `drc.OutputKinds` binary proto File (`--output-kinds`), or None.",
        "own_decks": "Depset of package-owned deck Files read under `package_root`.",
        "package_root": "Directory path for `--package-root` (execroot-relative), or empty string.",
        "pdk_files": "Depset of PDK Files read under `pdk_root` (including the `pdk_root` marker).",
        "pdk_root": "Directory path for `--pdk-root` (execroot-relative), or empty string.",
    },
)

def _package_dir(file):
    parts = [p for p in (file.root.path, file.owner.workspace_root, file.owner.package) if p]
    return "/".join(parts)

def _match_pdk_file(rel, pattern):
    if "*" not in pattern:
        return rel == pattern
    prefix, _, suffix = pattern.partition("*")
    if "*" in suffix or "/" in suffix:
        fail("unsupported wildcard in pdk_files_include: %r (only a single `*` in the filename is supported)" % pattern)
    if not (rel.startswith(prefix) and rel.endswith(suffix)):
        return False
    if len(rel) < len(prefix) + len(suffix):
        return False
    middle = rel[len(prefix):len(rel) - len(suffix)]
    return "/" not in middle

def _drc_config_impl(ctx):
    decks = ctx.file.decks
    output_kinds = ctx.file.output_kinds
    own_decks = ctx.files.own_decks
    pdk_root_file = ctx.file.pdk_root
    package_root_file = ctx.file.package_root

    pdk_root = ""
    if pdk_root_file != None:
        pdk_root = pdk_root_file.dirname or "."

    package_root = ""
    if package_root_file != None:
        package_root = package_root_file.dirname or "."
    elif own_decks:
        pkg_dirs = {_package_dir(f): True for f in own_decks}
        if len(pkg_dirs) != 1:
            fail("%s: `own_decks` must belong to one package when `package_root` is omitted, got %s" % (
                ctx.label,
                sorted(pkg_dirs.keys()),
            ))
        pkg_dir = pkg_dirs.keys()[0]
        if "/" not in pkg_dir:
            fail("%s: cannot infer parent `package_root` from package %r; pass `package_root`" % (
                ctx.label,
                pkg_dir,
            ))
        package_root = pkg_dir.rpartition("/")[0] or "."

    raw_pdk_files = list(ctx.files.pdk_files)
    if ctx.attr.pdk_files_include:
        if pdk_root_file == None:
            fail("%s: `pdk_files_include` requires `pdk_root`" % ctx.label)
        pdk_prefix = "" if pdk_root == "." else pdk_root + "/"
        rel_by_file = []
        for f in raw_pdk_files:
            if pdk_prefix and not f.path.startswith(pdk_prefix):
                fail("%s: `pdk_files` entry %r is not under `pdk_root` %r" % (ctx.label, f.path, pdk_root))
            rel = f.path[len(pdk_prefix):] if pdk_prefix else f.path
            rel_by_file.append((rel, f))
        selected = []
        seen_paths = {}
        for pattern in ctx.attr.pdk_files_include:
            matched = 0
            for rel, f in rel_by_file:
                if _match_pdk_file(rel, pattern):
                    matched += 1
                    if f.path not in seen_paths:
                        seen_paths[f.path] = True
                        selected.append(f)
            if matched == 0:
                fail("%s: `pdk_files_include` pattern %r matched no file in `pdk_files`" % (ctx.label, pattern))
        raw_pdk_files = selected

    own_list = list(own_decks) + ([package_root_file] if package_root_file != None else [])
    pdk_list = raw_pdk_files + ([pdk_root_file] if pdk_root_file != None else [])
    own_depset = depset(own_list)
    pdk_depset = depset(pdk_list)
    all_files = depset(
        [decks] + ([output_kinds] if output_kinds != None else []),
        transitive = [own_depset, pdk_depset],
    )
    return [
        DefaultInfo(
            files = all_files,
            runfiles = ctx.runfiles(transitive_files = all_files),
        ),
        DrcConfigInfo(
            decks = decks,
            output_kinds = output_kinds,
            own_decks = own_depset,
            package_root = package_root,
            pdk_files = pdk_depset,
            pdk_root = pdk_root,
        ),
    ]

drc_config = rule(
    implementation = _drc_config_impl,
    doc = "Bundles a PDK's compiled DRC deck list, output classifications, package-owned decks, and PDK files.",
    attrs = {
        "decks": attr.label(
            mandatory = True,
            allow_single_file = [".binpb"],
            doc = "Compiled `drc.Decks` binary proto (`--config`).",
        ),
        "output_kinds": attr.label(
            allow_single_file = [".binpb"],
            doc = "Optional compiled `drc.OutputKinds` binary proto (`--output-kinds`).",
        ),
        "own_decks": attr.label_list(
            allow_files = True,
            doc = "Package-owned deck files read under `package_root` (`package_deck`).",
        ),
        "package_root": attr.label(
            allow_single_file = True,
            doc = "Optional marker file in the `--package-root` directory; defaults to the parent of `own_decks`'s package.",
        ),
        "pdk_files": attr.label_list(
            allow_files = True,
            doc = "PDK files read by the configured decks under `pdk_root`.",
        ),
        "pdk_files_include": attr.string_list(
            doc = "Optional `pdk_root`-relative paths or single-directory filename globs (`dir/*.rb`) narrowing `pdk_files` to only what the decks read.",
        ),
        "pdk_root": attr.label(
            allow_single_file = True,
            doc = "Marker file in the `--pdk-root` directory (for example `@pdk//:PDK_ROOT`).",
        ),
    },
)

def _drc_check_impl(ctx):
    config = ctx.attr.config[DrcConfigInfo]
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    files = ctx.actions.declare_directory(ctx.label.name + "_files")
    args = ctx.actions.args()
    args.add("--config", config.decks)
    if config.output_kinds != None:
        args.add("--output-kinds", config.output_kinds)
    if config.pdk_root:
        args.add("--pdk-root", config.pdk_root)
    if config.package_root:
        args.add("--package-root", config.package_root)
    args.add("--gds", ctx.file.gds)
    if ctx.attr.named:
        args.add("--top", ctx.attr.top)
    args.add("--report", report)
    args.add("--files", files.path)
    direct_inputs = [ctx.file.gds, config.decks]
    if config.output_kinds != None:
        direct_inputs.append(config.output_kinds)
    ctx.actions.run(
        executable = ctx.attr._check[DefaultInfo].files_to_run,
        arguments = [args],
        inputs = depset(direct_inputs, transitive = [config.own_decks, config.pdk_files]),
        outputs = [report, files],
        # Tool launchers find bash through the same PATH as genrules.
        use_default_shell_env = True,
        env = {"OMP_NUM_THREADS": "1"},
        mnemonic = "DrcCheck",
        progress_message = "Checking %{label} with the PDK's decks",
    )
    return [
        DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report, files])),
        OutputGroupInfo(native_reports = depset([files])),
    ]

_drc_check = rule(
    implementation = _drc_check_impl,
    doc = "Run every configured deck; violations are data, tool failures fail the action.",
    attrs = {
        "config": attr.label(mandatory = True, providers = [DrcConfigInfo]),
        "gds": attr.label(mandatory = True, allow_single_file = [".gds"]),
        # Whether the caller named a top, "" among them (`drc_check`).
        "named": attr.bool(),
        "top": attr.string(),
        "_check": attr.label(default = "//third_party/drc:check", executable = True, cfg = "exec"),
    },
)

def drc_check(name, gds, config, top = None, **kwargs):
    """Run every configured deck on `gds` as a build action.

    Violations are data; tool failures fail the action.

    Args:
      name: The target, whose report is `<name>.binpb`.
      gds: The GDS to check.
      config: The `drc_config` target (`DrcConfigInfo`) bundling the decks and
        the files they read.
      top: The cell to check, passed as given, "" too, which the program
        refuses; by default None, the GDS's one top cell, as a GDS that a
        build action makes has a top that its action names.
      **kwargs: The rule's common attributes, as `testonly`.
    """
    _drc_check(
        name = name,
        gds = gds,
        config = config,
        # Only None stands for no top: any other value is the rule's to
        # check, as a top of no string, 0 or False, was refused before.
        top = "" if top == None else top,
        named = top != None,
        **kwargs
    )
