# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Pinned, data-only copies of published rules and SKY130 HD cells."""

_SKY_BUILD = """package(default_visibility = ["//visibility:public"])
exports_files([
    "docs/known_issues.rst",
    "docs/rules/layers/table-f2a-lvs.tsv",
    "docs/rules/rcx/capacitance-fringe-downward.tsv",
    "docs/rules/rcx/resistance-values.tsv",
])
filegroup(
    name = "sources",
    srcs = glob([
        "docs/rules/**/*.csv",
        "docs/rules/**/*.rst",
        "docs/known_issues.rst",
        "docs/contents/**/*.rst",
        "docs/verification.rst",
    ]),
)
"""

_GF_BUILD = """package(default_visibility = ["//visibility:public"])
exports_files([
    "docs/analog/spice/elec_specs/tables_clear/5_General_Specification1.csv",
    "docs/analog/spice/elec_specs/tables_clear/5_General_Specification2.csv",
    "docs/analog/spice/elec_specs/tables_clear/5_General_Specification6.csv",
    "docs/physical_verification/design_manual/drm_02.rst",
])
filegroup(
    name = "sources",
    srcs = glob([
        "docs/physical_verification/design_manual/tables_clear/*.csv",
        "docs/physical_verification/design_manual/drm_*.rst",
    ]),
)
"""

_HD_BUILD = """package(default_visibility = ["//visibility:public"])
exports_files(["sky130A/libs.ref/sky130_fd_sc_hd/gds/sky130_fd_sc_hd.gds"])
"""

def _source_archive_impl(rctx):
    source = rctx.attr.source
    if source == "skywater":
        commit = "7198cf647113f56041e02abf3eb623692820c5e1"
        url = "https://github.com/google/skywater-pdk/archive/%s.tar.gz" % commit
        sha256 = "82fa372bd6a526821e8f031ddcd04eee24b68e7efc011d01dac4e91828389270"
        prefix = "skywater-pdk-%s" % commit
        build = _SKY_BUILD
    elif source == "gf180mcu":
        commit = "de3240d7529a6970437ac3344820aaae7839f215"
        url = "https://github.com/google/gf180mcu-pdk/archive/%s.tar.gz" % commit
        sha256 = "e2501730175a16294af95a4a8882d7cc142a703f1da8e56110b69bcc46eea834"
        prefix = "gf180mcu-pdk-%s" % commit
        build = _GF_BUILD
    else:
        commit = "f6eeac7dad085ffcc829ccfd721f7b4ce39edcf7"
        url = "https://github.com/fossi-foundation/ciel-releases/releases/download/sky130-%s/sky130_fd_sc_hd.tar.zst" % commit
        sha256 = "47ad968db10c1bd776ce1bff72f2f3103668b0a606e62f6f1d531d58d9646c79"
        prefix = ""
        build = _HD_BUILD

    # GitHub's /archive/ tarballs are not guaranteed byte-stable: a hash
    # change there can be a re-archive rather than a source revision.
    rctx.download_and_extract(url = url, sha256 = sha256, stripPrefix = prefix)
    rctx.file("BUILD.bazel", build)

source_archive = repository_rule(
    implementation = _source_archive_impl,
    attrs = {"source": attr.string(mandatory = True, values = ["skywater", "gf180mcu", "sky130_hd"])},
)
