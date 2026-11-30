# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Fetches open PDK builds published by ciel (github.com/fossi-foundation/ciel).

Ciel splits each PDK build into several archives that must be extracted into
the same directory, since files in one (e.g. ngspice libraries in "common")
refer to files in another (e.g. device models in "sky130_fd_pr").
"""

load(":gf180mcu.bzl", "install_gf180mcu_pr", "install_gf180mcu_pv")

def _ciel_pdk_impl(rctx):
    base = "https://github.com/fossi-foundation/ciel-releases/releases/download/%s-%s" % (rctx.attr.family, rctx.attr.commit)
    for archive, sha256 in rctx.attr.archives.items():
        rctx.download_and_extract(url = "%s/%s.tar.zst" % (base, archive), sha256 = sha256)
    install_gf180mcu_pr(rctx)
    install_gf180mcu_pv(rctx)
    for patch in rctx.attr.patches:
        rctx.patch(patch, strip = 1)

    # A copy of each variant's Magic tech files, and a magicrc that loads them,
    # for the parasitic extraction alone, which `extraction_patches` patch;
    # DRC and LVS read the pinned file.
    if rctx.attr.extraction_patches:
        for variant in rctx.attr.variants:
            magic = "%s/libs.tech/magic" % variant
            copy = "%s/libs.tech/magic_extraction" % variant

            # The root tech file includes sibling sections. Copy all of them
            # so extraction-only patches also reach what those includes load.
            for source in rctx.path(magic).readdir():
                if source.basename.endswith(".tech"):
                    rctx.file("%s/%s" % (copy, source.basename), rctx.read(source))
            rc = rctx.read("%s/%s.magicrc" % (magic, variant))
            loads = "tech load $PDK_ROOT/%s/%s.tech" % (magic, variant)
            if loads not in rc:
                fail("%s.magicrc doesn't %s" % (variant, loads))
            rctx.file(
                "%s/%s.magicrc" % (copy, variant),
                rc.replace(loads, "tech load $PDK_ROOT/%s/%s.tech" % (copy, variant)),
            )
    for patch in rctx.attr.extraction_patches:
        rctx.patch(patch, strip = 1)

    # Marker file in the root of the PDK, so that users can find PDK_ROOT from
    # a runfiles path.
    rctx.file("PDK_ROOT", "")
    build = ['exports_files(["PDK_ROOT"])', ""]
    for variant in rctx.attr.variants:
        build.append("""filegroup(
    name = "{variant}",
    srcs = ["PDK_ROOT"] + glob(
        ["{variant}/**"],
        # KLayout's technology files are most of the size of some PDKs (170 MB
        # for gf180mcu); DRC only needs its rule decks, below.
        exclude = ["{variant}/libs.tech/klayout/**"],
    ),
    visibility = ["//visibility:public"],
)

# Only model inputs belong in cached solver actions.
filegroup(
    name = "{variant}_simulation",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/ngspice/**", "{variant}/libs.ref/**/spice/**"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# The models of the PDK's other simulators, against which tests compare
# what Ledare restores of its ngspice models' mismatch.
filegroup(
    name = "{variant}_xyce",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/xyce/**"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# Magic's rc file, technology file and device generator, which LVS and
# DRC's Magic decks read, and the parasitic extraction, which loads its
# technology file from the copy below where there is one: its rc file adds the libraries' layouts
# to Magic's search path too, which Magic never opens, as it reads every
# cell of a layout from its GDS.
filegroup(
    name = "{variant}_magic",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/magic/**"]),
    visibility = ["//visibility:public"],
)

# The copy of the Magic technology and its included sections that parasitic
# extraction reads, with its magicrc, where the PDK has extraction patches.
filegroup(
    name = "{variant}_magic_extraction",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/magic_extraction/**"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# The PDK's device libraries as GDS, which the DRC package's tests run its
# decks over.
filegroup(
    name = "{variant}_gds",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.ref/*/gds/**"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# netgen's setup, which LVS reads.
filegroup(
    name = "{variant}_netgen",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/netgen/**"]),
    visibility = ["//visibility:public"],
)

# KLayout's DRC decks: gf180mcu's in tech/drc, sky130's in drc.
filegroup(
    name = "{variant}_klayout_drc",
    srcs = glob(
        [
            "{variant}/libs.tech/klayout/drc/**",
            "{variant}/libs.tech/klayout/tech/drc/**",
        ],
        allow_empty = True,
        exclude = ["{variant}/libs.tech/klayout/tech/drc/testing/**"],
    ),
    visibility = ["//visibility:public"],
)

# KLayout's fill scripts, which fill a block's layout with the PDK's own
# dummies (gf180mcu's in tech/scripts).
filegroup(
    name = "{variant}_klayout_fill",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/klayout/tech/scripts/fill_*.rb"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# KLayout's LVS deck, without its tests: gf180mcu's in tech/lvs, sky130's
# in lvs. For tests that hold what Ledare draws to the foundry's LVS.
filegroup(
    name = "{variant}_klayout_lvs",
    srcs = ["PDK_ROOT"] + glob(
        [
            "{variant}/libs.tech/klayout/tech/lvs/**",
            "{variant}/libs.tech/klayout/lvs/**",
        ],
        allow_empty = True,
        exclude = ["{variant}/libs.tech/klayout/tech/lvs/testing/**"],
    ),
    visibility = ["//visibility:public"],
)

# The LVS derivation cited by the GF antenna upstream-bug record.
filegroup(
    name = "{variant}_klayout_lvs_derivations",
    srcs = glob(["{variant}/libs.tech/klayout/tech/lvs/rule_decks/general_derivations.lvs"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# The diode PCells cited by the GF diode upstream-bug record.
filegroup(
    name = "{variant}_klayout_diode_pcells",
    srcs = glob(["{variant}/libs.tech/klayout/tech/pymacros/cells/draw_diode.py"], allow_empty = True),
    visibility = ["//visibility:public"],
)

# KLayout's layer properties: the colours and patterns of the layers, for
# rendering layouts.
filegroup(
    name = "{variant}_klayout_layers",
    srcs = ["PDK_ROOT"] + glob(["{variant}/libs.tech/klayout/tech/*.lyp"]),
    visibility = ["//visibility:public"],
)
""".format(variant = variant))
    rctx.file("BUILD.bazel", "\n".join(build))

ciel_pdk = repository_rule(
    implementation = _ciel_pdk_impl,
    attrs = {
        "archives": attr.string_dict(mandatory = True, doc = "Archive name (without .tar.zst) to sha256."),
        "commit": attr.string(mandatory = True, doc = "open_pdks commit of the ciel build."),
        "extraction_patches": attr.label_list(doc = "Patches to the copy of each variant's Magic tech files that the parasitic extraction reads, <variant>/libs.tech/magic_extraction/*.tech, relative to the PDK's root, with one leading path component stripped."),
        "family": attr.string(mandatory = True, doc = "PDK family, e.g. sky130."),
        "gf180mcu_fd_pr_commit": attr.string(doc = "Full commit SHA of the primitive sources to install over the Ciel build, before patches."),
        "gf180mcu_fd_pr_repository": attr.string(default = "fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pr", doc = "GitHub primitive repository; may name a fork while testing upstream fixes."),
        "gf180mcu_fd_pr_sha256": attr.string(doc = "SHA-256 of the primitive source archive at gf180mcu_fd_pr_commit."),
        "gf180mcu_fd_pv_commit": attr.string(doc = "Full commit SHA of the verification sources to install over the Ciel build, before patches."),
        "gf180mcu_fd_pv_repository": attr.string(default = "fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pv", doc = "GitHub verification repository; may name a fork while testing upstream fixes."),
        "gf180mcu_fd_pv_sha256": attr.string(doc = "SHA-256 of the verification source archive at gf180mcu_fd_pv_commit."),
        "patches": attr.label_list(doc = "Patches to apply to the PDK, relative to its root, with one leading path component stripped."),
        "variants": attr.string_list(mandatory = True, doc = "PDK variants to expose as filegroups, e.g. sky130A."),
    },
)
