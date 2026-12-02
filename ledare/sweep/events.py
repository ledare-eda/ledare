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
variants' pools share. A cause goes to the report of each entry that names
it, and to nothing else, but one of a variant's own targets, its analysis
or its action, which is the variant's error, once (proposals/bazel_sweeps.md,
"The table").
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

# A cause of an entry's failure: ("analysis", <label>), a target whose
# analysis failed it, "" where the event file names none; or ("action",
# <label>, <primary output>), a failed action that it waited on; or
# ("target", <label>, <words>), its own failure, which names no action.
Cause = tuple[str, ...]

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
    holds, up to Bazel's next line of its own; else that message."""
    message = action.get("failureDetail", {}).get("message", "")
    stderr = _path(action.get("stderr", {}).get("uri", ""))
    if stderr is not None and stderr.exists():
        said = stderr.read_text(errors="replace").strip()
        if said:
            return said
    # The console prints the message whole, after Bazel's words of where the
    # action failed, and then the action's stderr, on lines of their own.
    at = console.find(message) if message else -1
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
    aborted: dict[str, str] = {}
    actions: dict[tuple[str, str], dict[str, Any]] = {}
    unnamed: dict[tuple[str, str], str] = {}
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
            actions[(label, found.get("primaryOutput", ""))] = event.get("action", {})
        elif kind in ("configuredLabel", "unconfiguredLabel") and "aborted" in event:
            aborted[label] = event["aborted"].get("description", "")

        # The sweep's own entries alone, by their exact labels; not an
        # aspect's events of them.
        if kind not in ("targetConfigured", "targetCompleted") or "aspect" in found:
            continue
        where = entries.get(label)
        if where is None:
            continue
        named = causes.setdefault(where, [])
        if "aborted" in event:
            # Its analysis failed: the targets that failed it are its
            # children. Bazel may send an entry's abort twice, once without
            # them: the placeholder goes where no event names one.
            for child in event.get("children", []):
                for which in ("configuredLabel", "unconfiguredLabel"):
                    if which in child:
                        cause = ("analysis", canonical(child[which].get("label", "")))
                        if cause not in named:
                            named.append(cause)
            unnamed[where] = event["aborted"].get("description", "")
        elif kind == "targetCompleted":
            completed = event.get("completed", {})
            if completed.get("success"):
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
                    )
                    if cause not in named:
                        named.append(cause)
            if len(named) == before:
                detail = completed.get("failureDetail", {}).get("message", "")
                named.append(("target", label, detail or "its build failed"))
    for where, description in unnamed.items():
        if not any(cause[0] == "analysis" for cause in causes[where]):
            causes[where].append(("analysis", "", description))

    reports: list[tuple[str, str, Path]] = []
    for (variant, check), ids in built.items():
        for file in _files(sets, ids):
            local = _path(file.get("uri", ""))
            if local is not None and local.suffix in (".binpb", ".txtpb"):
                reports.append((variant, check, local))
    printed = _ESCAPES.sub("", "".join(console))

    def said(cause: Cause) -> str:
        if cause[0] == "analysis":
            words = aborted.get(cause[1], "") if cause[1] else cause[2]
            lines = words.strip().splitlines()
            return f"the analysis of {cause[1] or 'its target'} failed: " + (
                lines[-1] if lines else ""
            )
        if cause[0] == "target":
            return f"{cause[1]} failed: {cause[2]}"
        action = actions.get((cause[1], cause[2]), {})
        mnemonic = action.get("type", "")
        return f"{cause[1]}'s {mnemonic or 'action'} failed:\n" + _words(
            action, printed
        )

    failures: dict[tuple[str, str], str] = {}
    errors: dict[str, list[str]] = {}
    for (variant, check), named in causes.items():
        mine = []
        for cause in named:
            if cause[0] != "target" and own.get(cause[1]) == variant:
                # One of the variant's own targets failed, which every one of
                # its reports needs: the variant's error, once, whichever
                # entries name it.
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
