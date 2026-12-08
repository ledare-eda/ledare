# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The arguments rule for a block's per-PDK sign-off test (`//ledare/signoff/judge`).

Reads `LedareBlockInfo` and `LedareSignoffReportsInfo`, emits the judge's
section-based arguments file (`ledare/signoff/judge/arguments.rs`), and gathers
the PDK list, PDK manifest files, reports, the DRC run's decks and its judge
configuration, the sign-off tool's configuration, extracted exceptions,
guideline declines, transient figures, and estimate reasons into runfiles.
"""

load(
    ":block_info.bzl",
    "LedareBlockInfo",
    "LedareChildBaselinesInfo",
    "check_process",
    "effective_child_baselines",
)
load(":internal.bzl", "INTERNAL")
load(":listing.bzl", "LINE_BREAKS")
load(":runfiles.bzl", "rlocationpath")
load(":signoff_reports.bzl", "LedareSignoffReportsInfo")

visibility(INTERNAL)

LedareSignoffArgumentsInfo = provider(
    doc = "A target's per-PDK sign-off judge arguments file and metadata.",
    fields = {
        "block": "The target's report label (`LedareBlockInfo.block`).",
        "circuit_only": "Whether these arguments are for a circuit-only sign-off.",
        "file": "The `.args` File written by `signoff_arguments`.",
        "label": "The canonical repository-qualified Label (`LedareBlockInfo.label`).",
        "pdk": "The process.",
    },
)

def _write_arguments_file(ctx, args):
    """Writes `args` to `<label>.args`, one per line, refusing bad lines."""
    for arg in args:
        problem = None
        breaks = [name for character, name in LINE_BREAKS.items() if character in arg]
        if not arg:
            problem = "is empty"
        elif breaks:
            problem = "is more than a line: it has %s" % breaks[0]
        elif arg.startswith("@"):
            problem = "the runner would read as the path of another file of arguments"
        if problem:
            fail("%s: a file of arguments, one a line, can't carry the argument %r, which %s" % (ctx.label, arg, problem))
    out = ctx.actions.declare_file(ctx.label.name + ".args")
    ctx.actions.write(out, "".join([arg + "\n" for arg in args]))
    return out

def _signoff_arguments_impl(ctx):
    info = ctx.attr.block[LedareBlockInfo]
    reports = ctx.attr.reports[LedareSignoffReportsInfo]
    pdk = reports.pdk
    check_process(info, pdk)
    pdk_info = info.pdks[pdk]

    args = [
        "--pdk-list=" + rlocationpath(ctx, pdk_info.list),
        "--block=" + info.block,
    ]
    files = [pdk_info.list]

    if pdk_info.runfiles_manifest:
        args.append("--pdk-manifest=" + rlocationpath(ctx, pdk_info.runfiles_manifest))
        files.append(pdk_info.runfiles_manifest)
        files.append(pdk_info.descriptor)
    if reports.circuit_only:
        if ctx.attr.base_baselines != None or ctx.attr.child_baselines:
            fail("%s: circuit-only sign-off inherits no child baselines" % ctx.label)
        args.append("--circuit-only")
        laid_out_children = []
    else:
        self_inputs = info.effective_inputs[pdk]
        args.append("--self-inputs=" + rlocationpath(ctx, self_inputs))
        files.append(self_inputs)
        effective_children = effective_child_baselines(
            ctx.label,
            info,
            ctx.attr.base_baselines,
            ctx.attr.child_baselines,
            pdk,
        )
        laid_out_children = [
            (field, effective_children[field])
            for field in sorted(effective_children)
            if effective_children[field].reports != None
        ]
        for field, child_bl in laid_out_children:
            args.append("--child-inputs=%s|%s|%s" % (
                field,
                child_bl.block,
                rlocationpath(ctx, child_bl.effective_inputs),
            ))
            files.append(child_bl.effective_inputs)

    # Precompute per-target lookups once so entry iteration stays O(entries).
    by_check = info.exceptions.get(pdk, {})
    estimate_reasons = info.estimate_reasons.get(pdk, {})
    signoff_estimates = estimate_reasons.get("signoff")
    guideline_file = info.guideline_files.get(pdk)
    transient_file = info.transient_figures_files.get(pdk)

    # Map each reader key to the sorted sign-off estimates it owns on this PDK,
    # so the judge routes shared `estimates_signoff.binpb` declines/overrides
    # strictly to their owning entries independent of `--test_filter` or list order.
    owners_by_reader = {}
    for est in sorted(pdk_info.estimates, key = lambda e: e.name):
        if est.fills == "signoff":
            for reader in est.readers:
                owners_by_reader.setdefault(reader, []).append(est.name)

    # Secondary SignoffReport for DRC package guidelines, where the PDK lists
    # a sign-off tool; the DRC judge fails a G13 judgment that needs it where
    # the list names none.
    signoff_run = reports.families.get("signoff")

    used_signoff_estimates = False

    for entry in pdk_info.checks:
        if entry.kind != "tool":
            continue
        key = entry.key
        report_entry = reports.entries.get(key)
        run = report_entry.run if report_entry else None
        shape = entry.tool.shape

        if not run:
            # In circuit-only mode, layout-only sign-off entries that own
            # estimates in the shared `estimates_signoff.binpb` still declare
            # ownership (without `--report`) so the judge does not misattribute
            # their declines to a circuit-mode entry.
            if reports.circuit_only and shape == "signoff" and signoff_estimates and key in owners_by_reader:
                args.append("--entry=" + key)
                args.append("--estimates=%s|%s" % (pdk, rlocationpath(ctx, signoff_estimates)))
                for est_name in owners_by_reader[key]:
                    args.append("--owns-estimate=" + est_name)
                used_signoff_estimates = True
            continue

        args.append("--entry=" + key)
        args.append("--report=" + rlocationpath(ctx, run.report))
        files.append(run.report)

        if shape == "drc":
            if run.files:
                args.append("--files=" + rlocationpath(ctx, run.files))
                files.append(run.files)

            # The decks that the run read, to which the judge holds the
            # report, and its judge-only configuration: what the decks'
            # rules mean.
            if run.decks:
                args.append("--decks=" + rlocationpath(ctx, run.decks))
                files.append(run.decks)
            for cfg in run.config.to_list():
                args.append("--config=" + rlocationpath(ctx, cfg))
                files.append(cfg)
            listed_file = by_check.get(key)
            if listed_file:
                args.append("--listed=%s|%s" % (key, rlocationpath(ctx, listed_file)))
                files.append(listed_file)
            if key == "drc":
                if guideline_file:
                    args.append("--listed-guidelines=" + rlocationpath(ctx, guideline_file))
                    files.append(guideline_file)
                if signoff_run:
                    args.append("--signoff-report=" + rlocationpath(ctx, signoff_run.report))
                    files.append(signoff_run.report)
                for field, child_bl in laid_out_children:
                    child_signoff = child_bl.reports.families.get("signoff")
                    if child_signoff:
                        args.append("--child-signoff-report=%s|%s" % (
                            field,
                            rlocationpath(ctx, child_signoff.report),
                        ))
                        files.append(child_signoff.report)
        elif shape == "signoff":
            # The sign-off tool's configuration, filled, whose hazards'
            # sources the judge's summary names.
            for cfg in run.config.to_list():
                args.append("--config=" + rlocationpath(ctx, cfg))
                files.append(cfg)
            listed_file = by_check.get(key)
            if listed_file:
                args.append("--listed=%s|%s" % (key, rlocationpath(ctx, listed_file)))
                files.append(listed_file)
            if signoff_estimates and key in owners_by_reader:
                args.append("--estimates=%s|%s" % (pdk, rlocationpath(ctx, signoff_estimates)))
                for est_name in owners_by_reader[key]:
                    args.append("--owns-estimate=" + est_name)
                used_signoff_estimates = True
        elif shape == "pool_check":
            if run.family != key:
                args.append("--pool-check=" + run.family)
            listed_file = by_check.get(key)
            if listed_file:
                args.append("--listed=%s|%s" % (key, rlocationpath(ctx, listed_file)))
                files.append(listed_file)
            if signoff_run and not reports.circuit_only:
                args.append("--signoff-report=" + rlocationpath(ctx, signoff_run.report))
                files.append(signoff_run.report)
            pool_owners = owners_by_reader.get(key) or owners_by_reader.get(run.family)
            if signoff_estimates and pool_owners:
                args.append("--estimates=%s|%s" % (pdk, rlocationpath(ctx, signoff_estimates)))
                for est_name in pool_owners:
                    args.append("--owns-estimate=" + est_name)
                used_signoff_estimates = True
            if run.family == "voltages" and transient_file:
                args.append("--transient-figures=" + rlocationpath(ctx, transient_file))
                files.append(transient_file)

        for field, child_bl in laid_out_children:
            child_entry = child_bl.reports.entries.get(key)
            child_run = child_entry.run if child_entry else None
            if child_run:
                args.append("--child-report=%s|%s" % (field, rlocationpath(ctx, child_run.report)))
                files.append(child_run.report)

    if used_signoff_estimates:
        files.append(signoff_estimates)

    out = _write_arguments_file(ctx, args)
    files.append(out)
    return [
        DefaultInfo(
            files = depset([out]),
            runfiles = ctx.runfiles(transitive_files = depset(files)),
        ),
        LedareSignoffArgumentsInfo(
            block = info.block,
            circuit_only = reports.circuit_only,
            file = out,
            label = info.label,
            pdk = pdk,
        ),
    ]

# The sign-off judge's arguments (`//ledare/signoff/judge`), a file of them,
# one per line, read as `@<rlocation>`: the PDK's compiled `PdkList`, the block
# label, the PDK manifest, `--circuit-only` when judging a circuit-only run (or
# `--self-inputs` and laid-out children's `--child-inputs` when laid out), and
# one `--entry=<key>` section per listed tool entry with its report, its run's
# configuration (and of DRC its decks), extracted exceptions, guideline
# declines, transient figures, estimate reasons, and laid-out children's
# per-entry `--child-report`s (plus `--signoff-report` for DRC package
# guidelines and laid-out pool checks' `tested_children`).
signoff_arguments = rule(
    implementation = _signoff_arguments_impl,
    attrs = {
        # For a laid-out variant, its base block's `<base>_<pdk>_child_baselines`,
        # from which unchanged children's baselines are inherited without a cycle
        # through this target's own `<name>_<pdk>_child_baselines`.
        "base_baselines": attr.label(providers = [LedareChildBaselinesInfo]),
        "block": attr.label(mandatory = True, providers = [LedareBlockInfo]),
        # For a laid-out target, its own declared children's
        # `<child>_<pdk>_child_baselines`, keyed by parameter field.
        "child_baselines": attr.string_keyed_label_dict(providers = [LedareChildBaselinesInfo]),
        # The block's `name_<pdk>_signoff_reports` or `name_<pdk>_circuit_signoff_reports`.
        "reports": attr.label(mandatory = True, providers = [LedareSignoffReportsInfo]),
    },
)

def _signoff_tree_arguments_impl(ctx):
    root = ctx.attr.baselines[LedareChildBaselinesInfo]
    stack = [(root, False)]
    seen = {}
    ordered = []
    for _ in range(10000):
        if not stack:
            break
        node, expanded = stack.pop()
        key = str(node.label)
        if key in seen:
            continue
        if expanded:
            seen[key] = True
            ordered.append(node)
        else:
            stack.append((node, True))
            for field in reversed(sorted(node.children)):
                child = node.children[field]
                if str(child.label) not in seen:
                    stack.append((child, False))
    if stack:
        fail("%s: sign-off hierarchy traversal exceeded 10000 steps" % ctx.label)

    args = ["--tree"] + [
        "--target-args=%s|%s" % (str(node.label), rlocationpath(ctx, node.arguments.file))
        for node in ordered
    ]
    out = _write_arguments_file(ctx, args)
    runfiles = ctx.runfiles(
        files = [out] + [node.arguments.file for node in ordered],
    ).merge_all([node.arguments.runfiles for node in ordered])
    return [DefaultInfo(
        files = depset([out]),
        runfiles = runfiles,
    )]

# The arguments file for `<name>_<pdk>_signoff_tree` (`//ledare/signoff/judge`
# in `--tree` mode): traverses `baselines` and its effective `children`
# transitively in deterministic post-order (children sorted by field before
# their parents), deduplicating targets by canonical repository-qualified
# `Label`, and merges every unique target's sign-off arguments runfiles.
signoff_tree_arguments = rule(
    implementation = _signoff_tree_arguments_impl,
    attrs = {
        "baselines": attr.label(mandatory = True, providers = [LedareChildBaselinesInfo]),
    },
)
