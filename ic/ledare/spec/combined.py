"""Which requests of a stage one solver session simulates.

A sky130A session is almost all loading the models, about 1 s of CPU,
where an operating point takes milliseconds. So the requests of a stage
whose decks share every line up to what they save, which differ only in
their testbenches' own sources' DC values (a corner's supplies, or a test's
DC inputs at them), simulate in one session (`key`, `sessions`), which the
simulator writes (`simulator.combined_request`): their shared lines, then
each request's own, which set its sources by `alter` and run its analyses.
Only decks of operating points and AC analyses without Monte Carlo seeds
share any (`_Simulator.shares`), and each of them sets its sources so,
alone or not: ngspice carries no state from one request's analyses to the
next's that moves a result, so a request's results are the same, to the
bit, whatever shares its session. The plans name each session of several
with its requests (`Preparation.combined`), by which `Results` reads a
request's result from its session's.
"""

from __future__ import annotations

import hashlib
from collections import defaultdict
from collections.abc import Mapping

from ic.ledare.sim import session_pb2


def key(request: session_pb2.SessionRequest, shared: int) -> str | None:
    """What the requests that may share a session with `request` share,
    whose deck's first `shared` characters are its shared lines
    (`PreparedSession.shared`): a digest of those lines and of its
    `.spiceinit`; None for a request that simulates alone (`shared` 0)."""
    if not shared:
        return None
    if not 0 < shared < len(request.deck) or request.deck[shared - 1] != "\n":
        raise ValueError(f"a deck can't share its first {shared} characters")
    found = hashlib.sha256(request.deck[:shared].encode())
    for line in request.spiceinit:
        found.update(b"\0" + line.encode())
    return found.hexdigest()


def sessions(keys: Mapping[str, str | None]) -> list[tuple[str, ...]]:
    """The solver sessions of the requests whose digests `keys` holds, each
    with its `key`: by their requests, a request alone where no other has
    its key, or with every request that has it, in the order of their
    digests; the sessions in the order of their first requests' digests."""
    by_key: dict[str, list[str]] = defaultdict(list)
    alone: list[tuple[str, ...]] = []
    for digest in sorted(keys):
        found = keys[digest]
        if found is None:
            alone.append((digest,))
        else:
            by_key[found].append(digest)
    return sorted([*alone, *(tuple(members) for members in by_key.values())])
