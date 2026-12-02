# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a build's event file says of a sweep of Bazel targets: the reader of
`ledare_sweep`'s `<name>_table` (ledare/sweep/sweep_table.py).

A sweep's suite expands into one top-level target of each report, its
entry, which Bazel analyses and builds apart, and the event file
(`bazel build --build_event_json_file=<file>`) names each one's own root
causes. The sweep's manifest lists its own targets by label, each entry with
its variant and its check, and each variant's own targets: `read` takes
those labels and no other, so that another sweep's entries in the same
event file are none of its, whatever their names. Of each entry, its report
where it built, and where it didn't, its own root causes: the targets whose
analysis failed it, or the failed actions that it waited on, its report's
own or a target's that names no variant, as a solver stage that two
variants' pools share, each by its event's kind, label and configuration.
A cause goes to the report of each entry that names it, and to nothing
else, but the failure of one of a variant's own targets, its analysis or
its action, where no entry of the variant built: that is the variant's
error, once, as it kept every report of the variant from building
(proposals/bazel_sweeps.md, "The table"). An entry that Bazel stopped for
another reason than a failure of analysis, as `SKIPPED`, says so, and an
entry that built but whose report the event file names where the reader
can't read it, as a remote cache's `bytestream://`, is that report's
failure, so that no report is missing without a word.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

from google.protobuf import text_format

from ledare.sweep import sweep_pb2

# A cause of an entry's failure, each by the event that names it: ("analysis",
# <its id's kind>, <label>, <configuration id>), a target whose analysis
# failed it, the kind `configuredLabel` or, of a target that failed to load,
# `unconfiguredLabel`; ("aborted", <reason>, <words>), its analysis, where no
# event names the target that failed it, or what else stopped it; ("action",
# <label>, <primary output>, <configuration id>), a failed action that it
# waited on; ("target", <label>, <words>), its build's own failure, which
# names no action; or ("unread", <label>, <words>), a report that it built
# that the reader can't read.
Cause = tuple[str, ...]

# The reasons of an abort that are a failure of analysis, whose children
# name the targets that failed it.
_ANALYSIS = ("ANALYSIS_FAILURE", "LOADING_FAILURE")

# What a remote build of a sweep needs, so that the event file names its
# reports by their local paths, which it downloads (docs/sweeps.md).
_REMOTE = (
    "build with --nobuild_event_json_file_path_conversion, and with the "
    "reports downloaded, as --remote_download_outputs=toplevel does"
)

# What Bazel's console colours its words with, which the event file's
# progress keeps.
_ESCAPES = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")

# The lines that Bazel's console writes of its own, which end a failed
# action's words in its progress.
_BAZEL_LINES = (
    "[",
    "INFO:",
    "ERROR:",
    "WARNING:",
    "DEBUG:",
    "FAILED:",
    "Analyzing:",
    "Loading:",
    "Computing",
    "Fetching",
    "Target ",
    "Aspect ",
    "Use --",
    "Build ",
    "Elapsed time",
)


def canonical(label: str) -> str:
    """`label` as the event file writes one of the main repository's: without
    the `@@` that `str` of a Label of it starts with."""
    return label[2:] if label.startswith("@@//") else label


@dataclass(frozen=True)
class Read:
    """What an event file says of a sweep's entries.

    `reports`: each file of each entry that built, its variant, its check
    and its path. `failures`: each entry's failure that is its own report's,
    its words, by variant and check. `errors`: each variant's own failure,
    its words, by variant."""

    reports: list[tuple[str, str, Path]]
    failures: dict[tuple[str, str], str]
    errors: dict[str, str]


def manifest_of(path: Path) -> sweep_pb2.SweepManifest:
    """The sweep's manifest at `path`, its `<name>_manifest.txtpb`."""
    return text_format.Parse(path.read_text(), sweep_pb2.SweepManifest())


def _path(uri: str) -> Path | None:
    """The local file of a `file://` URI, or None for another."""
    if not uri.startswith("file://"):
        return None
    return Path(unquote(urlparse(uri).path))


def _words(action: dict[str, Any], console: str) -> str:
    """A failed action's words: what it wrote to its stderr, which Bazel
    keeps in a file that its next command deletes, else as its console
    printed it, after the failure's own message, which the action's event
    holds, up to Bazel's next line of its own; else that message. The
    console's words are taken only where it prints the message once, as two
    configurations of one action fail with the same message, and the first
    one's words would be given to both."""
    message = action.get("failureDetail", {}).get("message", "")
    stderr = _path(action.get("stderr", {}).get("uri", ""))
    if stderr is not None and stderr.exists():
        said = stderr.read_text(errors="replace").strip()
        if said:
            return said
    # The console prints the message whole, after Bazel's words of where the
    # action failed, and then the action's stderr, on lines of their own.
    at = console.find(message) if message and console.count(message) == 1 else -1
    if at >= 0:
        said = []
        for line in console[at + len(message) :].splitlines()[1:]:
            if line.startswith(_BAZEL_LINES):
                break
            said.append(line)
        text = "\n".join(said).strip()
        if text:
            return text
    return message.splitlines()[0] if message else ""


def _files(sets: dict[str, dict[str, Any]], ids: list[str]) -> list[dict[str, Any]]:
    """The files of the named sets `ids` and of those that they name."""
    found = []
    seen: set[str] = set()
    pending = list(ids)
    while pending:
        named = pending.pop(0)
        if named in seen:
            continue
        seen.add(named)
        files = sets.get(named, {})
        found += files.get("files", [])
        pending += [nested["id"] for nested in files.get("fileSets", [])]
    return found


def _configuration(found: dict[str, Any]) -> str:
    """The configuration id of an event's id or of a child's, "" for none."""
    return found.get("configuration", {}).get("id", "")


def _report_files(
    sets: dict[str, dict[str, Any]], ids: list[str]
) -> tuple[list[Path], list[str]]:
    """The reports among the files of the named sets `ids`, an entry's
    default outputs: those that the reader can read, by their local paths,
    and why each other can't be."""
    readable: list[Path] = []
    unread: list[str] = []
    for file in _files(sets, ids):
        name = file.get("name", "")
        if not name.endswith((".binpb", ".txtpb")):
            continue
        uri = file.get("uri", "")
        local = _path(uri)
        if local is None:
            unread.append(f"the event file names its report {name} at {uri}: {_REMOTE}")
        elif not local.exists():
            unread.append(
                f"its report {name} is no longer at {local}, which a later "
                "build or a clean may have removed: build the sweep again"
            )
        else:
            readable.append(local)
    if not readable and not unread:
        unread.append("the event file names no report of it")
    return readable, unread


def read(path: Path, manifest: sweep_pb2.SweepManifest) -> Read:
    """What the build event file at `path` (JSON, one event a line) says of
    the sweep whose manifest is `manifest`: the reports that its entries
    built, and each failure, its entry's report's or its variant's."""
    entries = {
        canonical(entry.label): (entry.variant, entry.check)
        for entry in manifest.entries
    }
    own = {canonical(found.label): found.variant for found in manifest.own}
    sets: dict[str, dict[str, Any]] = {}
    built: dict[tuple[str, str], list[str]] = {}
    causes: dict[tuple[str, str], list[Cause]] = {}
    # Each aborted target's words, by its event's kind, label and
    # configuration id, so that two configurations of one label keep their
    # own.
    aborted: dict[tuple[str, str, str], str] = {}
    actions: dict[tuple[str, str, str], dict[str, Any]] = {}
    # Of each entry that Bazel stopped, by its reason, its words, where no
    # event names a target that failed it.
    stopped: dict[tuple[str, str], tuple[str, str]] = {}
    console: list[str] = []
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        event = json.loads(line)
        console.append(event.get("progress", {}).get("stderr", ""))
        key = event.get("id", {})
        kind = next(iter(key), "")
        found = key.get(kind, {})
        if not isinstance(found, dict):
            continue
        label = canonical(found.get("label", ""))
        if kind == "namedSet":
            sets[found.get("id", "")] = event.get("namedSetOfFiles", {})
        elif kind == "actionCompleted":
            actions[(label, found.get("primaryOutput", ""), _configuration(found))] = (
                event.get("action", {})
            )
        elif kind in ("configuredLabel", "unconfiguredLabel") and "aborted" in event:
            aborted[(kind, label, _configuration(found))] = event["aborted"].get(
                "description", ""
            )

        # The sweep's own entries alone, by their exact labels, whatever
        # their configuration; not an aspect's events of them.
        if kind not in ("targetConfigured", "targetCompleted") or "aspect" in found:
            continue
        where = entries.get(label)
        if where is None:
            continue
        named = causes.setdefault(where, [])
        if "aborted" in event:
            reason = event["aborted"].get("reason", "")
            description = event["aborted"].get("description", "")
            if reason not in _ANALYSIS:
                # Not a failure: Bazel's reason stays the entry's status,
                # which a report that built overrides.
                stopped[where] = (reason, description)
                continue
            # Its analysis failed: the targets that failed it are its
            # children. Bazel may send an entry's abort twice, once without
            # them: the placeholder goes where no event names one.
            for child in event.get("children", []):
                for which in ("configuredLabel", "unconfiguredLabel"):
                    if which in child:
                        cause = (
                            "analysis",
                            which,
                            canonical(child[which].get("label", "")),
                            _configuration(child[which]),
                        )
                        if cause not in named:
                            named.append(cause)
            if not any(cause[0] == "analysis" for cause in named):
                stopped[where] = (reason, description)
        elif kind == "targetCompleted":
            completed = event.get("completed", {})
            if completed.get("success"):
                # Built, if with no default outputs, so that its report's
                # absence is named rather than lost.
                built.setdefault(where, [])
                for group in completed.get("outputGroup", []):
                    if group.get("name") == "default":
                        built.setdefault(where, []).extend(
                            fileset["id"] for fileset in group.get("fileSets", [])
                        )
                continue
            # Its build failed: the failed actions that it waited on, its
            # root causes, are its children.
            before = len(named)
            for child in event.get("children", []):
                if "actionCompleted" in child:
                    action = child["actionCompleted"]
                    cause = (
                        "action",
                        canonical(action.get("label", "")),
                        action.get("primaryOutput", ""),
                        _configuration(action),
                    )
                    if cause not in named:
                        named.append(cause)
            if len(named) == before:
                detail = completed.get("failureDetail", {}).get("message", "")
                named.append(("target", label, detail or "its build failed"))

    # What built: each readable report, and of an entry whose report can't be
    # read, why, as its failure, which no report it built overrides.
    reports: list[tuple[str, str, Path]] = []
    labels = {where: label for label, where in entries.items()}
    for where, ids in built.items():
        readable, unread = _report_files(sets, ids)
        reports += [(where[0], where[1], local) for local in readable]
        causes[where] = [("unread", labels[where], words) for words in unread]
    for where, (reason, description) in stopped.items():
        if where not in built and not any(
            cause[0] == "analysis" for cause in causes.get(where, [])
        ):
            causes.setdefault(where, []).append(("aborted", reason, description))
    printed = _ESCAPES.sub("", "".join(console))

    def said(cause: Cause) -> str:
        if cause[0] == "analysis":
            _, which, label, configuration = cause
            lines = aborted.get((which, label, configuration), "").strip().splitlines()
            return f"the analysis of {label} failed: " + (lines[-1] if lines else "")
        if cause[0] == "aborted":
            reason, description = cause[1], cause[2]
            lines = description.strip().splitlines()
            if reason in _ANALYSIS:
                return "the analysis of its target failed: " + (
                    lines[-1] if lines else ""
                )
            return f"Bazel stopped it ({reason or 'no reason'})" + (
                f": {lines[-1]}" if lines else ""
            )
        if cause[0] == "unread":
            return f"{cause[1]} built, but the reader can't read it: {cause[2]}"
        if cause[0] == "target":
            return f"{cause[1]} failed: {cause[2]}"
        action = actions.get((cause[1], cause[2], cause[3]), {})
        mnemonic = action.get("type", "")
        return f"{cause[1]}'s {mnemonic or 'action'} failed:\n" + _words(
            action, printed
        )

    # A variant of which no entry built, whose own target failed, failed
    # whole: that is its error, once. Where an entry of it built, the failure
    # of its own target is each report's that it kept from building, as a
    # failed merge of its requirements keeps its layout's checks.
    whole = {variant for variant, _ in causes} - {variant for variant, _ in built}
    failures: dict[tuple[str, str], str] = {}
    errors: dict[str, list[str]] = {}
    for (variant, check), named in causes.items():
        mine = []
        for cause in named:
            owned = (
                cause[0] in ("analysis", "action")
                and own.get(cause[2] if cause[0] == "analysis" else cause[1]) == variant
            )
            if owned and variant in whole:
                words = said(cause)
                if words not in errors.setdefault(variant, []):
                    errors[variant].append(words)
            else:
                mine.append(said(cause))
        if mine:
            failures[(variant, check)] = "\n".join(mine)
    return Read(
        reports=reports,
        failures=failures,
        errors={variant: "\n".join(words) for variant, words in errors.items()},
    )
