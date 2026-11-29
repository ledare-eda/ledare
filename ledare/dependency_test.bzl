# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that programs don't carry what they mustn't, judged when the build
is analysed: that they don't carry a file in their runfiles, what keeps
the sign-off file's messages out of the programs that draw and plan, which
`ledare_block` and `ledare_variant` give every block
(`name_signoff_imports_test`), and what keeps heavy libraries and the
PDKs' files out of the programs that don't use them; and that no action's
program contains a library tagged `judges`, a test's judging code
(`name_judging_imports_test`); and that they depend on no target of a list,
through any attribute, as a crate that an extension links statically
(`no_target_test`)."""

load(":users.bzl", "USERS")

visibility(USERS)

def _name(label):
    return "//%s:%s" % (label.package, label.name) if not label.repo_name else str(label)

def _files(target):
    """A target's own files.

    Args:
      target: The target: a library, a filegroup, a rule.

    Returns:
      Its DefaultInfo's files (a library's sources, a filegroup's files, a
      rule's outputs), and, of a target of another repository, the files of
      its runfiles that are that repository's: a distribution's packages,
      which its library carries as data, each a directory
      (tools/python/rules_python_precompiled_directories.patch).
    """
    files = target[DefaultInfo].files.to_list()
    if target.label.repo_name:
        files += [
            f
            for f in target[DefaultInfo].default_runfiles.files.to_list()
            if f.owner and f.owner.repo_name == target.label.repo_name
        ]
    return files

def _own(targets, allowed):
    """The targets' own files but those of `allowed`.

    Args:
      targets: The targets whose files to take (`_files`).
      allowed: The targets whose files to leave out.

    Returns:
      Each target's files' short paths, by the target's name.
    """
    excluded = {f.short_path: True for target in allowed for f in _files(target)}
    return {
        _name(target.label): {f.short_path: True for f in _files(target) if f.short_path not in excluded}
        for target in targets
    }

def _no_dependency_test_impl(ctx):
    patterns = ctx.attr.forbidden_suffixes + ctx.attr.forbidden_directories
    if not ctx.attr.forbidden and not ctx.attr.forbidden_targets and not patterns:
        fail("%s forbids nothing: give `forbidden`, `forbidden_targets`, `forbidden_suffixes` or `forbidden_directories`" % ctx.label)
    for directory in ctx.attr.forbidden_directories:
        if not directory.endswith("/"):
            fail("%s: a forbidden directory ends in /, as %s doesn't" % (ctx.label, directory))
    owned = _own(ctx.attr.forbidden_targets, ctx.attr.allowed)
    for target, paths in owned.items():
        if not paths:
            fail("%s: %s has no file of its own, but those of `allowed`, so the test can't tell" % (ctx.label, target))
    problems = []
    seen = {}
    for program in ctx.attr.programs:
        carried = {f.short_path: True for f in program[DefaultInfo].default_runfiles.files.to_list()}
        found = sorted([path for path in ctx.attr.forbidden if path in carried])
        found += sorted([
            "%s (%s)" % (target, sorted([path for path in paths if path in carried])[0])
            for target, paths in owned.items()
            if [path for path in paths if path in carried]
        ])
        found += [
            "%s (%s)" % (pattern, matching[0])
            for pattern, matching in [
                (suffix, sorted([path for path in carried if path.endswith(suffix)]))
                for suffix in ctx.attr.forbidden_suffixes
            ] + [
                (directory, sorted([path for path in carried if path.startswith(directory)]))
                for directory in ctx.attr.forbidden_directories
            ]
            if matching
        ]
        for item in found:
            seen[item.split(" (")[0]] = True
        if ctx.attr.expected and not found:
            problems.append("%s carries none of %s, so the test can't tell" % (_name(program.label), ", ".join(ctx.attr.forbidden + owned.keys() + patterns)))
        elif not ctx.attr.expected and found:
            problems.append("%s carries %s in its runfiles" % (_name(program.label), ", ".join(found)))
    if ctx.attr.expected:
        for item in ctx.attr.forbidden + owned.keys() + patterns:
            if item not in seen:
                problems.append("none of the programs carries %s, so the test can't tell" % item)
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for problem in problems:
        lines.append("echo %s >&2" % _shell_quoted(problem))
    if problems and not ctx.attr.expected:
        lines.append("echo %s >&2" % _shell_quoted(ctx.attr.why))
    lines.append("exit %d" % (1 if problems else 0))
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script)]

def _shell_quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"

# Passes when none of `programs` carries, in its runfiles, which is what a
# program can import or read, any of `forbidden`, each a file's short path,
# or any file of `forbidden_targets`' own (a library's sources, a
# filegroup's files, a rule's outputs, a distribution's packages) but those
# of `allowed`, so that a
# program may carry the PDK's Magic setup and nothing else of its tree; nor
# any file whose short path ends in one of `forbidden_suffixes`, as `.py`,
# or stands under one of `forbidden_directories`, each a directory's short
# path that ends in `/`, so that a program of Rust's carries no Python, nor
# any file of a package, of whatever target, as `data` would give it;
# with `expected`, when every one carries one, and each of them is carried
# by one, so that a test of the test shows that a file of that path exists,
# and that a target's files are what the programs carry, as a rename, or a
# library whose files moved, would otherwise pass every test silently. The
# verdict is taken at analysis, so the test's action is a script of a few
# lines that reruns only when the verdict changes.
no_dependency_test = rule(
    implementation = _no_dependency_test_impl,
    attrs = {
        "allowed": attr.label_list(allow_files = True),
        "expected": attr.bool(),
        "forbidden": attr.string_list(),
        "forbidden_directories": attr.string_list(),
        "forbidden_suffixes": attr.string_list(),
        "forbidden_targets": attr.label_list(allow_files = True),
        "programs": attr.label_list(mandatory = True),
        # Why none may carry them, which a failure prints.
        "why": attr.string(),
    },
    test = True,
)

# The tag of a library that holds a test's judging code, which no action's
# program may contain (decisions/verification.md, "No action's program
# contains a test's judging code"). A tag enters no action, so tagging a
# library reruns nothing.
JUDGES = "judges"

JudgingInfo = provider(
    doc = "The libraries tagged `judges` that a target depends on, and the judging libraries' sources that it names itself.",
    fields = {
        "direct": "A depset of `(node, judge, source)` tuples where `node` is tagged `judges` (`source = None`) or directly names a judging library's source (`source = <label>`).",
        "edges": "A depset of `(parent, child)` tuples along edges that can reach a judge.",
        "found": "A dict from each such library's name, or a source's with its library's, to a path of targets' names from this target down to it, the library's or the source's last.",
        "is_judge": "Whether this target itself carries the `judges` tag.",
        "root": "The target's name as recorded in `edges` and `direct`.",
    },
)

_OwnInfo = provider(
    doc = "Of a judging library of the inventory: whether it carries the tag, and its sources.",
    fields = {
        "sources": "Its `srcs`' names, with those of the tagged targets of its package that it is made of, as a PyO3 module's extension holds its Rust.",
        "tagged": "Whether it is tagged `judges`.",
    },
)

JudgesInfo = provider(
    doc = "The inventory of the judging libraries (`judging_libraries`).",
    fields = {
        "sources": "A dict from each source's name to its library's.",
        "untagged": "The names of the libraries of the inventory that aren't tagged `judges`.",
    },
)

def _own_aspect_impl(target, ctx):
    tagged = JUDGES in ctx.rule.attr.tags
    sources = [_name(f.owner) for f in getattr(ctx.rule.files, "srcs", [])] if tagged else []
    for attribute in ("deps", "extension"):
        for part in _attribute_targets(getattr(ctx.rule.attr, attribute, None)):
            if _OwnInfo in part and part.label.package == target.label.package:
                sources += part[_OwnInfo].sources
    return [_OwnInfo(sources = sources, tagged = tagged)]

# A listed library's tag and its sources: its own `srcs`, and those of the
# tagged targets of its package that it is made of through `deps` or a PyO3
# module's `extension` (tools/pyo3/defs.bzl), which `pyo3_module` tags as
# it tags the library.
_own_aspect = aspect(
    implementation = _own_aspect_impl,
    attr_aspects = ["deps", "extension"],
)

def _judging_libraries_impl(ctx):
    return [JudgesInfo(
        sources = {
            source: _name(judge.label)
            for judge in ctx.attr.judges
            for source in judge[_OwnInfo].sources
        },
        untagged = [_name(judge.label) for judge in ctx.attr.judges if not judge[_OwnInfo].tagged],
    )]

# The inventory of the libraries that hold a test's judging code, each of
# which must carry the tag `judges` (`judging_imports_found_test` holds
# it), so that a tag that goes missing fails a test; and whose sources no
# action's program may name directly, as a `data` file, which the tag
# doesn't mark (`_judging_aspect`). A new judging library is tagged and
# listed here.
judging_libraries = rule(
    implementation = _judging_libraries_impl,
    attrs = {
        "judges": attr.label_list(mandatory = True, aspects = [_own_aspect]),
    },
)

def _attribute_targets(value):
    """The targets in an attribute's value: a target, or a list or dict of them."""
    if type(value) == "Target":
        return [value]
    if type(value) == "list":
        return [item for item in value if type(item) == "Target"]
    if type(value) == "dict":
        return [item for item in value.keys() + value.values() if type(item) == "Target"]
    return []

def _judging_aspect_impl(target, ctx):
    name = _name(target.label)
    sources = ctx.attr._judges[JudgesInfo].sources
    found = {}
    direct_here = []
    edges_here = []
    transitive_direct = []
    transitive_edges = []
    is_judge = JUDGES in getattr(ctx.rule.attr, "tags", [])
    if is_judge:
        found[name] = [name]
        direct_here.append((name, name, None))
    seen_children = {}
    seen_direct = {}
    for attribute in dir(ctx.rule.attr):
        for dependency in _attribute_targets(getattr(ctx.rule.attr, attribute)):
            if JudgingInfo in dependency:
                info = dependency[JudgingInfo]
                if info.found:
                    if info.root not in seen_children:
                        seen_children[info.root] = True
                        edges_here.append((name, info.root))
                    transitive_direct.append(info.direct)
                    transitive_edges.append(info.edges)
                    for judge, path in info.found.items():
                        if judge not in found:
                            found[judge] = [name] + path
                continue

            # A judging library's own sources, or its parts', are found
            # with it. Record the direct naming unconditionally so cutting an
            # exempt sibling that already brought `judge` into `found` does
            # not hide this target's own direct reference to the source.
            source = _name(dependency.label)
            if source in sources and not is_judge:
                judge = "%s's source %s" % (sources[source], source)
                if judge not in seen_direct:
                    seen_direct[judge] = True
                    direct_here.append((name, judge, source))
                if judge not in found:
                    found[judge] = [name, source]
    return [JudgingInfo(
        found = found,
        direct = depset(direct_here, transitive = transitive_direct),
        edges = depset(edges_here, transitive = transitive_edges),
        is_judge = is_judge,
        root = name,
    )]

# Follows every attribute, the implicit ones too, which hold the programs
# of the rules' actions (their executables and tools), and through a
# generated file to the rule that generates it, and collects the libraries
# tagged `judges` that a target depends on, and the sources of the
# inventory's judging libraries that it names itself, with a path to each.
# It doesn't follow a rule's resolved toolchains: Ledare's own judging code
# is in no toolchain.
_judging_aspect = aspect(
    implementation = _judging_aspect_impl,
    attr_aspects = ["*"],
    apply_to_generating_rules = True,
    attrs = {
        "_judges": attr.label(default = Label("//ledare:judges"), providers = [JudgesInfo]),
    },
)

def _unexempt_found(target, exempt_names):
    """The judges reachable from `target` without passing through `exempt_names`, and which exempt names were cut."""
    info = target[JudgingInfo]
    if not info.found:
        return struct(found = {}, cut = {})
    if not exempt_names:
        return struct(found = info.found, cut = {})
    start = info.root
    if start in exempt_names:
        return struct(found = {}, cut = {})
    adj = {}
    for parent, child in info.edges.to_list():
        children = adj.get(parent)
        if children == None:
            adj[parent] = [child]
        elif child not in children:
            children.append(child)
    direct = {}
    for node, judge, source in info.direct.to_list():
        entries = direct.get(node)
        if entries == None:
            direct[node] = [(judge, source)]
        else:
            entries.append((judge, source))

    # BFS from `start` avoiding `exempt_names`. Every internal node on a
    # simple path is a key of `adj`, so at most `len(adj) + 1` layers exist.
    cut = {}
    parent_of = {start: None}
    frontier = [start]
    for _ in range(len(adj) + 1):
        if not frontier:
            break
        next_frontier = []
        for node in frontier:
            for child in adj.get(node, []):
                if child in exempt_names:
                    cut[child] = True
                    continue
                if child in parent_of:
                    continue
                parent_of[child] = node
                next_frontier.append(child)
        frontier = next_frontier

    found = {}
    for node in parent_of:
        for judge, source in direct.get(node, []):
            if judge in found:
                continue
            rev = []
            cur = node
            for _ in range(len(parent_of)):
                if cur == None:
                    break
                rev.append(cur)
                cur = parent_of[cur]
            path = list(reversed(rev))
            if source != None:
                path.append(source)
            found[judge] = path
    return struct(found = found, cut = cut)

def _no_judging_test_impl(ctx):
    if ctx.attr.expected and ctx.attr.exempt:
        fail("%s: `expected` and `exempt` cannot be set together" % ctx.label)
    problems = []
    if ctx.attr.expected:
        problems += [
            "%s, of the inventory of judging libraries (//ledare:judges), isn't tagged %s" % (judge, JUDGES)
            for judge in ctx.attr._judges[JudgesInfo].untagged
        ]
    exempt_names = {}
    exempt_entries = []
    seen_exempt = {}
    for target in ctx.attr.exempt:
        info = target[JudgingInfo]
        label = _name(target.label)
        if info.is_judge:
            fail("%s: %s is tagged %s and cannot be exempt (exempt an action's program, not a judge)" % (ctx.label, label, JUDGES))
        if target[DefaultInfo].files_to_run.executable == None:
            fail("%s: %s isn't executable and cannot be exempt (exempt an action's program, not a library)" % (ctx.label, label))
        if label not in seen_exempt:
            seen_exempt[label] = True
            if not info.found:
                problems.append(
                    "%s is exempt, but contains no library tagged %s (remove the stale exemption)" % (label, JUDGES),
                )
            else:
                exempt_entries.append((label, info.root))
        exempt_names[label] = True
        exempt_names[info.root] = True
    all_cut = {}
    for target in ctx.attr.actions:
        result = _unexempt_found(target, exempt_names)
        found = result.found
        for name in result.cut:
            all_cut[name] = True
        if ctx.attr.expected and not found:
            problems.append("%s depends on no library tagged %s, so the test can't tell" % (_name(target.label), JUDGES))
        elif not ctx.attr.expected:
            problems += [
                "%s's actions' programs contain %s, a test's judging code: %s" % (_name(target.label), judge, " -> ".join(found[judge]))
                for judge in sorted(found)
            ]
    for label, root in exempt_entries:
        if label not in all_cut and root not in all_cut:
            problems.append(
                "%s is exempt, but isn't reached by any target of `actions` (remove the unused exemption)" % label,
            )
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for problem in problems:
        lines.append("echo %s >&2" % _shell_quoted(problem))
    if problems and not ctx.attr.expected:
        lines.append("echo %s >&2" % _shell_quoted(
            "No action's program may contain a test's judging code, so that an edit of how a test judges reruns its tests alone: what a check and its test share goes in a library that judges nothing (decisions/verification.md, \"No action's program contains a test's judging code\")",
        ))
    lines.append("exit %d" % (1 if problems else 0))
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script)]

_NO_JUDGING_ATTRS = {
    "actions": attr.label_list(mandatory = True, aspects = [_judging_aspect]),
    # Executable programs narrowly exempted from the no-judging rule (manual
    # views). Each must be executable and not itself tagged `judges`; a judge
    # reachable only through an exempt program is dropped, and every exempt
    # program must contain a judge and be cut in at least one checked target's
    # graph so an exemption can't go stale.
    "exempt": attr.label_list(aspects = [_judging_aspect]),
    "expected": attr.bool(),
    "_judges": attr.label(default = Label("//ledare:judges"), providers = [JudgesInfo]),
}

# Passes when no target of `actions`, the targets whose rules make actions
# (a block's layout, its renders and its checks' reports), depends through
# any attribute, and so through no action's executable or tool, on a
# library tagged `judges`, nor names a source of the inventory's judging
# libraries; it names a path to each one found. With `exempt`, each entry
# must be an executable program not itself tagged `judges`; a judge reachable
# only through an exempt program is dropped, and each exempt program must
# contain a judge and be cut as some edge's child in at least one target of
# `actions` so an exemption can't go stale.
# With `expected`, when every library of the inventory carries the tag, and
# every target depends on a tagged library, so that a test of the test shows
# that the aspect finds the tag. The verdict is taken at analysis, as
# `no_dependency_test`'s: nothing of `actions` is built.
no_judging_test = rule(
    implementation = _no_judging_test_impl,
    attrs = _NO_JUDGING_ATTRS,
    test = True,
)

# Non-test sibling of `no_judging_test` running the identical implementation
# and aspect, for analysis tests of failing cases (so intentionally-failing
# fixtures never match `kind(".*judging.*", //...)`).
dependency_verdict_for_tests = rule(
    implementation = _no_judging_test_impl,
    attrs = _NO_JUDGING_ATTRS,
    executable = True,
)

_TargetsInfo = provider(
    doc = "The targets that a target depends on, through any attribute (`_targets_aspect`).",
    fields = {
        "labels": "A depset of the target's label and of every target's that it depends on.",
    },
)

def _targets_aspect_impl(target, ctx):
    reached = []
    for attribute in dir(ctx.rule.attr):
        for dependency in _attribute_targets(getattr(ctx.rule.attr, attribute)):
            if _TargetsInfo in dependency:
                reached.append(dependency[_TargetsInfo].labels)
    return [_TargetsInfo(labels = depset([target.label], transitive = reached))]

# Follows every attribute, the implicit ones too, as `_judging_aspect`
# does, and through a generated file to the rule that generates it, and
# collects every target that a target depends on: a crate that an
# extension links statically among them, which no runfiles show.
_targets_aspect = aspect(
    implementation = _targets_aspect_impl,
    attr_aspects = ["*"],
    apply_to_generating_rules = True,
)

def _in_packages(label, packages):
    """Whether `label` is of the main repository's `packages` or below one."""
    return not label.repo_name and any([
        label.package == package or label.package.startswith(package + "/")
        for package in packages
    ])

def _no_target_test_impl(ctx):
    if not ctx.attr.forbidden and not ctx.attr.forbidden_packages:
        fail("no_target_test needs forbidden targets or forbidden packages")
    problems = []
    seen = {}
    named = [_name(t.label) for t in ctx.attr.forbidden] + ["//%s/..." % p for p in ctx.attr.forbidden_packages]
    for program in ctx.attr.programs:
        labels = program[_TargetsInfo].labels.to_list()
        reached = {str(label): True for label in labels}
        found = [_name(target.label) for target in ctx.attr.forbidden if str(target.label) in reached]
        found += sorted({
            _name(label): True
            for label in labels
            if label != program.label and _in_packages(label, ctx.attr.forbidden_packages)
        }.keys())
        for item in found:
            seen[item] = True
        if ctx.attr.expected and not found:
            problems.append("%s depends on none of %s, so the test can't tell" % (_name(program.label), ", ".join(named)))
        elif not ctx.attr.expected and found:
            problems.append("%s depends on %s" % (_name(program.label), ", ".join(found)))
    if ctx.attr.expected:
        for target in ctx.attr.forbidden:
            if _name(target.label) not in seen:
                problems.append("none of the programs depends on %s, so the test can't tell" % _name(target.label))
    script = ctx.actions.declare_file(ctx.label.name + ".sh")
    lines = ["#!/bin/sh"]
    for problem in problems:
        lines.append("echo %s >&2" % _shell_quoted(problem))
    if problems and not ctx.attr.expected:
        lines.append("echo %s >&2" % _shell_quoted(ctx.attr.why))
    lines.append("exit %d" % (1 if problems else 0))
    ctx.actions.write(script, "\n".join(lines) + "\n", is_executable = True)
    return [DefaultInfo(executable = script)]

# Passes when none of `programs` depends, through any attribute, on any
# target of `forbidden`, nor on any target of a package of
# `forbidden_packages` or below one: what a program links, as an extension's
# crates, which `no_dependency_test`'s runfiles don't show, as well as what
# it carries. With `expected`, when every program depends on one, and each of
# them is depended on by one, so that a test of the test shows that the
# aspect finds them. The verdict is taken at analysis, as
# `no_dependency_test`'s: nothing of `programs` is built.
no_target_test = rule(
    implementation = _no_target_test_impl,
    attrs = {
        "expected": attr.bool(),
        "forbidden": attr.label_list(),
        # Packages of the main repository, "ledare/layout", none of whose
        # targets, nor those of the packages below them, any program may
        # depend on.
        "forbidden_packages": attr.string_list(),
        "programs": attr.label_list(mandatory = True, aspects = [_targets_aspect]),
        # Why none may depend on them, which a failure prints.
        "why": attr.string(),
    },
    test = True,
)
