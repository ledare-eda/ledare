# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That an edit of a pool's early stage reruns its later stage's compile
action and keeps its later stage's solves, whose requests keep their bytes
(acceptance case 8 of proposals/done/pdk_packages.md, "Step 6's gate"), as a
build's execution log after the edit shows it (check.sh): of the pool's
spawns, the later stage's `LedareCompile` ran, not taken from the cache, as
the earlier stage's state that it reads changed; each of its `LedareSimulate`
spawns was a cache hit; the earlier stage's own compile and a session of its
ran; and the two stages' invocations share no session.

Its arguments are the execution log (`--execution_log_json_file`), the
label of the pool's rounds but their stage, `<pool>_plan_`, and each round's
directories of requests, `--requests=<stage>=<directory>`, by which a solve's
spawn, which the solver target's label names, is its stage's: it reads its
request, named by its digest, at `…/<set>_requests/<digest>.binpb`."""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from typing import Any

_REQUEST = re.compile(r"_requests/([0-9a-f]{64})\.binpb$")


def spawns(text: str) -> list[dict[str, Any]]:
    """The spawns of an execution log of JSON, each an object, one after
    another."""
    decoder = json.JSONDecoder()
    found: list[dict[str, Any]] = []
    at = 0
    while True:
        while at < len(text) and text[at].isspace():
            at += 1
        if at == len(text):
            return found
        spawn, at = decoder.raw_decode(text, at)
        found.append(spawn)


def _hit(spawn: dict[str, Any]) -> bool:
    """Whether the spawn was taken from a cache rather than run."""
    return bool(spawn.get("cacheHit") or spawn.get("remoteCacheHit"))


def _sessions(spawn: dict[str, Any]) -> list[str]:
    """The sessions whose requests a solve's spawn reads, by their names."""
    found = []
    for given in spawn.get("inputs", []):
        request = _REQUEST.search(given.get("path", ""))
        if request:
            found.append(request.group(1))
    return found


def problems(
    found: list[dict[str, Any]], rounds: str, stages: dict[str, int]
) -> list[str]:
    """What the spawns `found` of an execution log after an edit of a
    pool's stage 0 show wrong of its stages 0 and 1, each in words, of the
    pool's rounds' label but their stage `rounds` and each of its sessions'
    stage by its name, `stages`; none where the edit reran stage 1's compile
    and kept its solves."""
    compiles: dict[int, list[bool]] = {}
    solves: dict[int, list[tuple[str, bool]]] = {}
    for spawn in found:
        label = spawn.get("targetLabel", "")
        if spawn.get("mnemonic") == "LedareCompile" and label.startswith(rounds):
            stage = label[len(rounds) :]
            if stage.isdigit():
                compiles.setdefault(int(stage), []).append(_hit(spawn))
        elif spawn.get("mnemonic") == "LedareSimulate":
            for session in _sessions(spawn):
                if session in stages:
                    solves.setdefault(stages[session], []).append(
                        (session, _hit(spawn))
                    )
    wrong = []
    for stage in (0, 1):
        if compiles.get(stage) != [False]:
            wrong.append(
                f"stage {stage}'s compile action ran {compiles.get(stage)!r} "
                "(each whether a cache hit), not once, afresh"
            )
    if not any(not hit for _, hit in solves.get(0, [])):
        wrong.append(f"no session of stage 0 ran again: {solves.get(0)!r}")
    later = solves.get(1, [])
    if not later or not all(hit for _, hit in later):
        wrong.append(f"stage 1's sessions weren't each a cache hit: {later!r}")
    return wrong


def stages_of(given: list[str]) -> tuple[dict[str, int], list[str]]:
    """Each session's stage, by its name, of the rounds' directories of
    requests `given`, each `<stage>=<directory>`; and the sessions that two
    stages ask for."""
    found: dict[str, int] = {}
    shared = []
    for value in given:
        stage, _, directory = value.partition("=")
        for name in sorted(os.listdir(directory)):
            session = name.removesuffix(".binpb")
            if found.setdefault(session, int(stage)) != int(stage):
                shared.append(session)
    return found, shared


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log")
    parser.add_argument("rounds")
    parser.add_argument("--requests", action="append", default=[])
    given = parser.parse_args()
    with open(given.log, encoding="utf-8") as handle:
        found = spawns(handle.read())
    stages, shared = stages_of(given.requests)
    wrong = problems(found, given.rounds, stages)
    if shared:
        wrong.append(f"the stages' invocations share sessions {shared}")
    for words in wrong:
        print(f"FAIL: {words}", file=sys.stderr)
    if wrong:
        sys.exit(1)
    print(
        "ok   stage 1's compile ran again, its sessions were cache hits, and "
        "stage 0's ran again; the stages share no session"
    )


if __name__ == "__main__":
    main()
