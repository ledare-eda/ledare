# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The `pdk_names` aspect: no non-test code of Ledare's names a PDK or a PDK
package, only `testonly` targets of `ledare` may depend on a PDK package, and
only `testonly` targets of `ledare` outside `ledare/toolbox` may depend on the
toolbox (decisions/pdks_and_tools.md, "Ledare's non-test code names no PDK or
PDK package, ...").

.bazelrc applies it to every build, as it does ty's (typecheck.bzl), sets
`--//ledare/lint:pdk_descriptors=//pdks:descriptors`, and asks for its output
group, `pdk_names`, so that `bazel test //...` fails on a PDK's name or a
forbidden dependency. It follows every label attribute (`attr_aspects = ["*"]`)
and output-file generating rules (`apply_to_generating_rules = True`), carrying
reachable PDK targets across the graph (including through `data`, generated
output files, and targets in other packages or external repositories) so a
non-test target of `ledare` fails analysis if it reaches a PDK target through
any edge. When the flag is left at its default (`//ledare/lint:no_pdk_descriptors`,
empty), the aspect emits no actions and returns an empty output group, so a
downstream module doesn't depend on any PDK package.

Of a non-test target in an ledare package of the main repository:
- Dependency check: fails analysis if any transitive dependency returns
  `PdkInfo` or lives in the PDK packages given by `//ledare/lint:pdk_descriptors`
  (including targets tagged `BLOCK_CODE`); and, of a target outside
  `ledare/toolbox`, if any transitive dependency lives in `ledare/toolbox`,
  the tools that a PDK may use (proposals/pdk_packages.md, "The dependency
  test"), but for its one exception, `_TOOLBOX_EXCEPTIONS`, until step 6 of
  proposals/pdk_packages.md: the symmetry calibration's targets, which may
  reach the ngspice simulator's deck compiler through their listed edges
  and nothing else of the toolbox, while what depends on them is held to
  the rule. The toolbox's
  targets are carried through every target, those outside `ledare`, external
  repositories' and a PDK's among them, whatever the descriptors' flag, and
  the toolbox's rule exempts no target that the flag selects, which the
  PDK's rule does. Bazel resolves an `alias` before an aspect sees the edge,
  so an alias anywhere that resolves into the toolbox is caught, and one of
  the toolbox's that resolves outside it isn't. A rule's
  private attribute is an edge of the targets that the rule makes, in the
  blocks' packages, which this check exempts: `toolbox_bzl_labels_test`
  refuses a toolbox label in the framework's `.bzl` files instead. The aspect
  follows no toolchain: an aspect follows a resolved toolchain only of a type
  that it names (`toolchains_aspects`, whose function is given a rule's kind
  and attributes, not its toolchain types), and no framework rule resolves a
  toolchain, as a PDK's tools reach the framework by `PdkInfo`
  (proposals/pdk_packages.md, the user's decision 1). A framework rule of a
  toolbox toolchain type would name the type's label, which
  `toolbox_bzl_labels_test` refuses; a toolchain of another type that the
  toolbox implemented is this check's hole.
- Source and command scan (skipped for targets tagged `BLOCK_CODE` and when
  `//ledare/lint:pdk_descriptors` is empty): reads source files of Python
  (`py_library`, `py_binary`), Rust (`rust_library`, `rust_binary`,
  `rust_shared_library`, `rust_proc_macro`, `rust_static_library`, plus
  `compile_data` files referenced by `include!` / `include_str!` /
  `include_bytes!`), JavaScript (`js_library`, `js_binary`, `js_run_binary`),
  and C/C++ (`cc_library`, `cc_binary`, including `hdrs` and `textual_hdrs`)
  targets, plus `cmd` / `cmd_bash` / `cmd_bat` / `cmd_ps` of `genrule` targets,
  in one `PdkNames` action (`pdk_names.py`). Fails closed at analysis if any
  other non-exempt rule kind carries `.py`, `.rs`, `.js`, `.mjs`, or C/C++
  source files. Generated files are not scanned.
"""

load("@rules_rust//rust:rust_common.bzl", "rust_common")
load("//ledare:pdk.bzl", "PdkInfo")
load("//ledare/sim/sessions:sessions.bzl", "sessions_reset")

# The tag of a block's code, which may name a PDK in its sources (exempt from
# the source scan, not from the dependency check), as a block whose layout
# differs between PDKs does (ledare_block, ledare/ledare.bzl).
BLOCK_CODE = "block-code"

# Tag on `//ledare/lint` `testonly` analysis-test rules whose
# `target_under_test` is a deliberately failing `manual` fixture, so the
# top-level aspect does not forward the fixture's failing `PdkNames` actions
# into the outer test build while the analysis test inspects `target_under_test`
# directly.
PDK_NAMES_SKIP = "pdk-names-skip"

_ANALYSIS_TEST_KINDS = (
    "_pdk_names_scanned_test",
    "_pdk_names_unset_test",
    "_pdk_names_select_descriptors_test",
    "_pdk_names_refused_test",
    "_pdk_names_refuses_pdk_dep_test",
    "_pdk_names_refuses_toolbox_dep_test",
    "_pdk_names_refuses_toolbox_dep_unset_test",
    "_pdk_names_refuses_toolbox_dep_as_descriptors_test",
)

# The dependency check's one exception (proposals/pdk_packages.md, "The
# dependency test"; decisions/pdks_and_tools.md, "Ledare's non-test code
# names no PDK or PDK package, ..."): the symmetry calibration, framework
# code whose planner and readings compile each stage with the ngspice
# simulator's deck compiler, which `//ledare/signoff/measure:prepared_rust`
# links, as `symmetry_measure_rust`, `plan_rust` and `read_rust` reach it.
# Each may reach the toolbox through the edges listed, its dependencies on
# those targets, and through no other: `prepared_rust` by its two on the
# compiler, the others by theirs on the calibration's crates, so that a new
# edge of one of them to the toolbox, even to the compiler's package, is
# refused. A target that depends on one is held to the rule. Step 6 of
# proposals/pdk_packages.md, which gives the planners the PDK's compile
# program, removes it. The edges are the main repository's targets as
# `<package>:<name>`, not labels, as no framework `.bzl` file names a label of
# the toolbox (toolbox_bzl_labels_test.py).
_PREPARED = "ledare/signoff/measure:prepared_rust"
_SYMMETRY_MEASURE = "ledare/signoff/measure:symmetry_measure_rust"
_TOOLBOX_EXCEPTIONS = {
    Label("//" + _PREPARED): [
        "ledare/toolbox/ngspice/compile:compile",
        "ledare/toolbox/ngspice/compile:prepared_session",
    ],
    Label("//" + _SYMMETRY_MEASURE): [_PREPARED],
    Label("//ledare/signoff/symmetry:plan_rust"): [_PREPARED, _SYMMETRY_MEASURE],
    Label("//ledare/signoff/symmetry:read_rust"): [_PREPARED, _SYMMETRY_MEASURE],
    # Two lint fixtures', so that analysis tests show that an exception
    # excuses its listed edge and no other (ledare/lint/BUILD.bazel).
    Label("//ledare/lint:toolbox_dep_fixture_within_exception"): [
        "ledare/toolbox/signoff:tools.bzl",
    ],
    Label("//ledare/lint:toolbox_dep_fixture_beyond_exception"): [
        "ledare/toolbox/signoff:tools.bzl",
    ],
}

def _is_edge(label, edges):
    """Whether `label`, of the main repository, is one of `edges`."""
    return not label.workspace_root and "%s:%s" % (label.package, label.name) in edges

_PDK_DESCRIPTORS_LABEL = Label("//ledare/lint:pdk_descriptors")
_PDK_NAMES_RUNTIME_LABEL = Label("//ledare/lint:pdk_names_runtime")

_PY_KINDS = ("py_library", "py_binary")
_RUST_KINDS = (
    "rust_library",
    "rust_binary",
    "rust_shared_library",
    "rust_proc_macro",
    "rust_static_library",
)

# `js_run_binary` expands in `@aspect_rules_js` into `_run_binary` together
# with its helper `_copy_to_bin` and `js_info_files` targets.
_JS_KINDS = (
    "js_library",
    "js_binary",
    "js_run_binary",
    "_run_binary",
    "_copy_to_bin",
    "js_info_files",
)
_CC_KINDS = ("cc_library", "cc_binary")
_CMD_ATTRS = ("cmd", "cmd_bash", "cmd_bat", "cmd_ps")

_PY_EXTENSIONS = ("py",)
_RUST_EXTENSIONS = ("rs",)
_JS_EXTENSIONS = ("js", "mjs")
_CC_EXTENSIONS = ("c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx")

_SOURCE_ATTRS = ("srcs", "hdrs", "textual_hdrs", "main", "entry_point", "crate_root")

_PdkNamesRuntimeInfo = provider(
    doc = "PDK descriptor files, resolved flag target, and scanner executable.",
    fields = {
        "files": "list of descriptor File objects from //ledare/lint:pdk_descriptors.",
        "flag_label": "Label of the target bound to //ledare/lint:pdk_descriptors.",
        "scanner": "FilesToRunProvider for //ledare/lint:pdk_names_tool.",
    },
)

def _pdk_names_runtime_impl(ctx):
    return [_PdkNamesRuntimeInfo(
        files = ctx.files.descriptors,
        flag_label = ctx.attr.descriptors.label,
        scanner = ctx.attr.scanner[DefaultInfo].files_to_run,
    )]

# Entered with `//ledare/sim/sessions:which` reset to `:none`, matching
# `judging_libraries` in `ledare/dependency_test.bzl`: `pdk_names` follows
# every attribute and reaches `//ledare/sim/sessions:solve` once per simulation
# round configuration. Resetting `which` before resolving both `descriptors`
# (target config, preserving `select()` on target flags) and `scanner` (exec
# config) avoids re-analysing the descriptors and the Python/protobuf exec
# toolchain once per simulation round.
pdk_names_runtime = rule(
    implementation = _pdk_names_runtime_impl,
    cfg = sessions_reset,
    attrs = {
        "descriptors": attr.label(
            default = "//ledare/lint:pdk_descriptors",
            allow_files = True,
        ),
        "scanner": attr.label(
            default = "//ledare/lint:pdk_names_tool",
            cfg = "exec",
            executable = True,
        ),
    },
)

_PdkClosureInfo = provider(
    doc = "PDK and toolbox target labels reachable transitively from a target.",
    fields = {
        "pdk_deps": "depset of PDK target label strings reachable from this target.",
        "toolbox_deps": "depset of label strings of `ledare/toolbox` targets reachable from this target, its own among them.",
    },
)

def _in_ledare(label):
    return not label.workspace_root and (
        label.package == "ledare" or label.package.startswith("ledare/")
    )

def _in_toolbox(label):
    return not label.workspace_root and (
        label.package == "ledare/toolbox" or label.package.startswith("ledare/toolbox/")
    )

def _pdk_packages(descriptors):
    if not descriptors.files:
        return []
    packages = {}
    flag_label = descriptors.flag_label
    if flag_label.package and not flag_label.workspace_root:
        packages[flag_label.package] = True
    for file in descriptors.files:
        if file.owner and file.owner.package and not file.owner.workspace_root:
            packages[file.owner.package] = True
    return sorted(packages.keys())

def _in_packages(label, packages):
    if label.workspace_root:
        return False
    for pkg in packages:
        if label.package == pkg or label.package.startswith(pkg + "/"):
            return True
    return False

def _attribute_targets(value):
    if type(value) == "Target":
        return [value]
    if type(value) == "list":
        return [item for item in value if type(item) == "Target"]
    if type(value) == "dict":
        return [item for item in value.keys() + value.values() if type(item) == "Target"]
    return []

def _is_main_source(file):
    return file.is_source and (not file.owner or not file.owner.workspace_root)

def _source_files(rule, attrs):
    seen = {}
    files = []
    for attr_name in attrs:
        for file in getattr(rule.files, attr_name, []):
            if _is_main_source(file) and file not in seen:
                seen[file] = True
                files.append(file)
    return files

def _fail_unsupported(target, rule, language, files, allowed_kinds):
    fail("%s, a %s, has %s sources, %s, which the pdk_names aspect reads of %s targets alone; make it one, or testonly" % (
        target.label,
        rule.kind,
        language,
        ", ".join([src.short_path for src in files]),
        ", ".join(allowed_kinds),
    ))

def _pdk_names_impl(target, ctx):
    rule = ctx.rule
    if (
        not target.label.workspace_root and
        target.label.package == "ledare/lint" and
        rule.kind in _ANALYSIS_TEST_KINDS and
        rule.attr.testonly and
        PDK_NAMES_SKIP in rule.attr.tags
    ):
        return [
            _PdkClosureInfo(pdk_deps = depset(), toolbox_deps = depset()),
            OutputGroupInfo(pdk_names = depset()),
        ]

    all_attr_targets = []
    for attribute in dir(rule.attr):
        all_attr_targets.extend(_attribute_targets(getattr(rule.attr, attribute)))

    # The toolbox's targets that this one reaches, its own among them, through
    # every edge and every target, a PDK's too, whose package uses the
    # toolbox, so that what reaches a PDK reaches its tools.
    transitive_toolbox = depset(
        [str(target.label)] if _in_toolbox(target.label) else [str(dep.label) for dep in all_attr_targets if _in_toolbox(dep.label)],
        transitive = [
            dep[_PdkClosureInfo].toolbox_deps
            for dep in all_attr_targets
            if _PdkClosureInfo in dep
        ],
    )

    runtime = ctx.attr._runtime[_PdkNamesRuntimeInfo]
    pdk_packages = _pdk_packages(runtime)
    if not _in_ledare(target.label) and (PdkInfo in target or _in_packages(target.label, pdk_packages)):
        return [
            _PdkClosureInfo(pdk_deps = depset([str(target.label)]), toolbox_deps = transitive_toolbox),
            OutputGroupInfo(pdk_names = depset()),
        ]

    checked = [
        dep[OutputGroupInfo].pdk_names
        for dep in all_attr_targets
        if OutputGroupInfo in dep and hasattr(dep[OutputGroupInfo], "pdk_names")
    ]

    direct_pdk = [
        str(dep.label)
        for dep in all_attr_targets
        if PdkInfo in dep or _in_packages(dep.label, pdk_packages)
    ]
    transitive_pdk = depset(
        direct_pdk,
        transitive = [
            dep[_PdkClosureInfo].pdk_deps
            for dep in all_attr_targets
            if _PdkClosureInfo in dep
        ],
    )

    dep_exempt = not _in_ledare(target.label) or rule.attr.testonly
    src_exempt = dep_exempt or (BLOCK_CODE in rule.attr.tags)

    if (
        not dep_exempt and
        target.label != _PDK_DESCRIPTORS_LABEL and
        target.label != _PDK_NAMES_RUNTIME_LABEL and
        target.label != runtime.flag_label
    ):
        pdk_deps = transitive_pdk.to_list()
        if pdk_deps:
            fail("%s depends on %s, in a PDK package; only testonly targets of ledare may depend on a PDK package" % (
                target.label,
                ", ".join(sorted(pdk_deps)),
            ))

    # Not the descriptors' flag, its runtime and the target that the flag
    # selects alone, which the PDK check exempts as they are a PDK's files by
    # their purpose: a target selected as the descriptors is held to the
    # toolbox's rule as it is under the flag's other values.
    if not dep_exempt and not _in_toolbox(target.label):
        edges = _TOOLBOX_EXCEPTIONS.get(target.label)
        if edges == None:
            toolbox_deps = transitive_toolbox.to_list()
        else:
            # What the target reaches through its other edges.
            toolbox_deps = depset(
                [str(dep.label) for dep in all_attr_targets if not _is_edge(dep.label, edges) and _in_toolbox(dep.label)],
                transitive = [
                    dep[_PdkClosureInfo].toolbox_deps
                    for dep in all_attr_targets
                    if not _is_edge(dep.label, edges) and _PdkClosureInfo in dep
                ],
            ).to_list()
        if toolbox_deps:
            fail("%s depends on %s, in the toolbox; only testonly targets of ledare outside ledare/toolbox may depend on the toolbox" % (
                target.label,
                ", ".join(sorted(toolbox_deps)[:5]) + (", ..." if len(toolbox_deps) > 5 else ""),
            ))

    closure_provider = _PdkClosureInfo(pdk_deps = transitive_pdk, toolbox_deps = transitive_toolbox)
    if not runtime.files or src_exempt:
        return [closure_provider, OutputGroupInfo(pdk_names = depset(transitive = checked))]

    all_sources = _source_files(rule, _SOURCE_ATTRS)
    py_sources = [f for f in all_sources if f.extension in _PY_EXTENSIONS]
    rust_sources = [f for f in all_sources if f.extension in _RUST_EXTENSIONS]
    js_sources = [f for f in all_sources if f.extension in _JS_EXTENSIONS]
    cc_sources = [f for f in all_sources if f.extension in _CC_EXTENSIONS]

    if py_sources and rule.kind not in _PY_KINDS:
        _fail_unsupported(target, rule, "Python", py_sources, _PY_KINDS)
    if rust_sources and rule.kind not in _RUST_KINDS:
        _fail_unsupported(target, rule, "Rust", rust_sources, _RUST_KINDS)
    if js_sources and rule.kind not in _JS_KINDS:
        _fail_unsupported(target, rule, "JavaScript", js_sources, _JS_KINDS)
    if cc_sources and rule.kind not in _CC_KINDS:
        _fail_unsupported(target, rule, "C/C++", cc_sources, _CC_KINDS)

    rust_root = None
    rust_compile_data = []
    if rule.kind in _RUST_KINDS and rust_sources:
        if rust_common.crate_info in target:
            root_file = target[rust_common.crate_info].root
            if root_file:
                if _is_main_source(root_file):
                    rust_root = root_file
                else:
                    for candidate in rust_sources:
                        if candidate.short_path == root_file.short_path or candidate.basename == root_file.basename:
                            rust_root = candidate
                            break
        if rust_root == None:
            crate_roots = [f for f in getattr(rule.files, "crate_root", []) if _is_main_source(f)]
            if crate_roots:
                rust_root = crate_roots[0]
            elif len(rust_sources) == 1:
                rust_root = rust_sources[0]
        if rust_root != None and rust_root not in rust_sources:
            rust_sources = [rust_root] + rust_sources
        rust_compile_data = _source_files(rule, ("compile_data",))

    cmds = []
    if rule.kind == "genrule":
        for attr_name in _CMD_ATTRS:
            value = getattr(rule.attr, attr_name, "")
            if value:
                cmds.append(attr_name + ":" + value)

    scan_sources = py_sources + rust_sources + js_sources + cc_sources
    if not scan_sources and not cmds:
        return [closure_provider, OutputGroupInfo(pdk_names = depset(transitive = checked))]

    output = ctx.actions.declare_file(rule.attr.name + ".pdk_names")
    args = ctx.actions.args()
    args.add_all(runtime.files, format_each = "--descriptor=%s")
    args.add_all(pdk_packages, format_each = "--package=%s")
    args.add(output, format = "--out=%s")
    if rust_root != None:
        args.add(rust_root, format = "--rust-root=%s")
    args.add_all(rust_compile_data, format_each = "--rust-data=%s")
    args.add_all(cmds, format_each = "--cmd=%s")
    args.add_all(scan_sources)
    ctx.actions.run(
        executable = runtime.scanner,
        arguments = [args],
        inputs = scan_sources + rust_compile_data + runtime.files,
        outputs = [output],
        mnemonic = "PdkNames",
        progress_message = "Checking %{label} for PDKs' names",
    )
    return [
        closure_provider,
        OutputGroupInfo(pdk_names = depset([output], transitive = checked)),
    ]

pdk_names = aspect(
    implementation = _pdk_names_impl,
    attr_aspects = ["*"],
    apply_to_generating_rules = True,
    attrs = {
        "_runtime": attr.label(
            default = Label("//ledare/lint:pdk_names_runtime"),
            providers = [_PdkNamesRuntimeInfo],
        ),
    },
)
