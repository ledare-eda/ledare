# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Install pinned GF180MCU primitive and verification sources over Ciel."""

def _replace(rctx, source, destination):
    rctx.delete(destination)
    rctx.rename(source, destination)

def _source_pin(rctx, library):
    commit = getattr(rctx.attr, library + "_commit")
    sha256 = getattr(rctx.attr, library + "_sha256")
    if not commit and not sha256:
        return None
    if rctx.attr.family != "gf180mcu" or not commit or not sha256:
        fail("%s needs family=gf180mcu, a commit and sha256" % library)
    if len(commit) != 40 or any([c not in "0123456789abcdef" for c in commit.elems()]):
        fail("%s_commit must be a full commit SHA" % library)
    return struct(
        commit = commit,
        sha256 = sha256,
        repository = getattr(rctx.attr, library + "_repository"),
    )

def _extract_source(rctx, pin, destination):
    rctx.download_and_extract(
        url = "https://github.com/%s/archive/%s.tar.gz" % (pin.repository, pin.commit),
        sha256 = pin.sha256,
        stripPrefix = "%s-%s" % (pin.repository.split("/")[-1], pin.commit),
        output = destination,
    )

def _record_source(rctx, variant, section, library, commit):
    # The imported metadata identifies the selected source; reference/build
    # retain the original Ciel build's provenance.
    nodeinfo = "%s/.config/nodeinfo.json" % variant
    info = json.decode(rctx.read(nodeinfo))
    info[section][library] = commit
    rctx.file(nodeinfo, json.encode_indent(info) + "\n")

def install_gf180mcu_pr(rctx):
    """Use the primitive repository's installed sources before local patches.

    These are the copies made by open_pdks' gf180mcu/Makefile.in. Its
    generated Magic libraries and tool setup remain those of the Ciel build.
    Each variant is extracted separately so rename preserves binary GDS too.

    Args:
        rctx: The Ciel repository's context, with its primitive source pin.
    """
    pin = _source_pin(rctx, "gf180mcu_fd_pr")
    if pin == None:
        return

    for variant in rctx.attr.variants:
        source = "_primitive"
        _extract_source(rctx, pin, source)
        tech = "%s/libs.tech" % variant
        klayout = "%s/klayout/tech" % tech
        for origin, destination in {
            "cells/klayout/pymacros/cells": "%s/pymacros/cells" % klayout,
            "cells/klayout/pymacros/klayout_api_cells": "%s/pymacros/klayout_api_cells" % klayout,
            "cells/klayout/pymacros/sealring_cells": "%s/pymacros/sealring_cells" % klayout,
            "cells/klayout/scripts": "%s/scripts" % klayout,
            "cells/xschem/gf180mcu_fd_pr": "%s/xschem/gf180mcu_fd_pr" % tech,
            "cells/xschem/tests": "%s/xschem/tests" % tech,
            "cells/xschem/xschem-menu": "%s/xschem/xschem-menu" % tech,
            "rules/klayout/macros": "%s/macros" % klayout,
        }.items():
            _replace(rctx, "%s/%s" % (source, origin), destination)

        # The compiled xschemrc belongs to open_pdks, not the source copy.
        rctx.delete("%s/xschem/symbols" % tech)
        rctx.symlink("%s/xschem/gf180mcu_fd_pr" % tech, "%s/xschem/symbols" % tech)
        for origin, destination, suffix in [
            ("tech/klayout", klayout, ""),
            ("cells/klayout/pymacros", "%s/pymacros" % klayout, ".lym"),
        ]:
            # These directories also hold files from other repositories.
            # Replace their primitive files while preserving subdirectories.
            for path in rctx.path(destination).readdir():
                if not path.is_dir and path.basename.endswith(suffix):
                    rctx.delete(path)
            for path in rctx.path("%s/%s" % (source, origin)).readdir():
                if not path.is_dir and path.basename.endswith(suffix):
                    _replace(rctx, path, "%s/%s" % (destination, path.basename))

        # Fixed GDS cells are installed without extraction by open_pdks.
        # Keep the PCells' source copies too: their generators read them.
        gds = "%s/libs.ref/gf180mcu_fd_pr/gds" % variant
        rctx.delete(gds)
        for directory in rctx.path("%s/pymacros/cells" % klayout).readdir():
            if directory.is_dir:
                for path in directory.readdir():
                    if path.basename.endswith(".gds"):
                        destination = "%s/%s" % (gds, path.basename)
                        if rctx.path(destination).exists:
                            fail("Duplicate primitive GDS name: %s" % path.basename)
                        rctx.symlink(path, destination)

        for simulator in ["ngspice", "xyce"]:
            destination = "%s/%s" % (tech, simulator)
            rctx.delete(destination)
            for path in rctx.path("%s/models/%s" % (source, simulator)).readdir():
                if path.basename.endswith(".spice"):
                    _replace(rctx, path, "%s/%s" % (destination, path.basename))
                    rctx.symlink(
                        "%s/%s" % (destination, path.basename),
                        "%s/%s.%s" % (destination, path.basename.removesuffix(".spice"), simulator),
                    )
        rctx.delete(source)

        _record_source(rctx, variant, "primitive", "gf180mcu_fd_pr", pin.commit)

def install_gf180mcu_pv(rctx):
    """Replace verification-owned directories before applying local patches.

    Args:
        rctx: The Ciel repository's context, with its verification source pin.
    """
    pin = _source_pin(rctx, "gf180mcu_fd_pv")
    if pin == None:
        return
    for variant in rctx.attr.variants:
        source = "_verification"
        _extract_source(rctx, pin, source)
        for directory in ["drc", "lvs", "d25"]:
            _replace(
                rctx,
                "%s/klayout/%s" % (source, directory),
                "%s/libs.tech/klayout/tech/%s" % (variant, directory),
            )
        rctx.delete(source)
        _record_source(rctx, variant, "verification", "gf180mcu_fd_pv", pin.commit)
