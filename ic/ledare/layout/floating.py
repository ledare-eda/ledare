"""Floating conductors taken out of an extracted netlist exactly, as the
couplings that they add between the nets around them
(decisions/verification.md, "A block's fill is extracted as floating
metal, ...").

A conductor that joins no net, as each square of a block's own fill, is a
node of the extracted netlist that only capacitors touch. It carries no
charge of its own, so its potential is the capacitively weighted mean of
its neighbours', and taking it out leaves between each two of them, i and j,
C_if·C_jf/ΣC_f besides what they had, ΣC_f its capacitance to all of them,
the substrate's net among them: the Schur complement of the capacitance
matrix, which the simulator then sees whole. Grounding the node instead
would turn its couplings into capacitance to ground and hide the coupling
that it adds; keeping it would leave the simulator a node with no DC path.
Nodes are taken out one at a time, the one with fewest neighbours first, so
that what they add between their neighbours stays few; each step is exact,
and so is the whole, as Gaussian elimination is in any order. No coupling
is dropped for being small.
"""

from __future__ import annotations

import heapq
import re
from collections.abc import Collection
from dataclasses import dataclass

# A capacitor's line as Magic writes it: name, two nodes, value, and maybe a
# comment.
_CAPACITOR = re.compile(r"^(C\S*)\s+(\S+)\s+(\S+)\s+(\S+)(.*)$", re.IGNORECASE)
_VALUE = re.compile(r"^([-+]?[0-9.]+(?:[eE][-+]?[0-9]+)?)([a-zA-Z]*)$")
_SCALE = {"": 1.0, "f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "a": 1e-18}


class FloatingError(ValueError):
    """A capacitor's value that this can't read."""


@dataclass(frozen=True)
class Taken:
    """What `eliminate` took out: the floating nodes, and the pairs of the
    other nodes whose capacitance it added to or added."""

    nodes: int
    pairs: int


def _farads(value: str) -> float:
    match = _VALUE.match(value)
    if match is None or match.group(2).lower() not in _SCALE:
        raise FloatingError(f"can't read the capacitance {value!r}")
    return float(match.group(1)) * _SCALE[match.group(2).lower()]


def _written(farads: float) -> str:
    return f"{farads * 1e15:.9g}f"


def _used(lines: list[str]) -> set[str]:
    """The nodes of `lines` that anything but a capacitor uses: the
    subcircuits' pins and every other element's nodes and words."""
    used: set[str] = set()
    for line in lines:
        words = line.split(";", 1)[0].split()
        if not words or words[0].startswith("*") or _CAPACITOR.match(line):
            continue
        keyword = words[0].lower()
        if keyword in (".ends", ".end"):
            continue
        if keyword.startswith("+"):
            used.update(w.lstrip("+") for w in words)
        else:
            used.update(words[2:] if keyword == ".subckt" else words[1:])
    # The global ground is never a conductor of the layout's.
    used.add("0")
    return used


def eliminate(spice: str, kept: Collection[str] = ()) -> tuple[str, Taken]:
    """`spice`, an extracted netlist, with every node that only capacitors
    touch taken out exactly (see the module's docstring), but those named
    in `kept` (the substrate's, where no pin is), and what was taken. A
    capacitor between two kept nodes keeps its line, with what the floating
    nodes added; a pair that had none gets a line after the last capacitor,
    `Cf` and a number its name, the pairs by name."""
    lines = spice.splitlines()
    used = _used(lines) | set(kept)
    caps: dict[str, dict[str, float]] = {}
    for line in lines:
        match = _CAPACITOR.match(line)
        if match is None:
            continue
        a, b, value = match.group(2), match.group(3), _farads(match.group(4))
        if a == b:
            continue
        caps.setdefault(a, {})
        caps.setdefault(b, {})
        caps[a][b] = caps[a].get(b, 0.0) + value
        caps[b][a] = caps[b].get(a, 0.0) + value
    floating = {node for node in caps if node not in used}
    if not floating:
        return spice, Taken(0, 0)
    added: dict[tuple[str, str], float] = {}
    heap = [(len(caps[node]), node) for node in sorted(floating)]
    heapq.heapify(heap)
    gone: set[str] = set()
    while heap:
        degree, node = heapq.heappop(heap)
        if node in gone or degree != len(caps[node]):
            continue
        gone.add(node)
        neighbours = caps.pop(node)
        for other in neighbours:
            del caps[other][node]
        total = sum(neighbours.values())
        names = sorted(neighbours)
        if total > 0:
            for k, i in enumerate(names):
                for j in names[k + 1 :]:
                    c = neighbours[i] * neighbours[j] / total
                    caps[i][j] = caps[i].get(j, 0.0) + c
                    caps[j][i] = caps[j].get(i, 0.0) + c
                    if i not in floating and j not in floating:
                        key = (i, j) if i < j else (j, i)
                        added[key] = added.get(key, 0.0) + c
        for other in names:
            if other in floating and other not in gone:
                heapq.heappush(heap, (len(caps[other]), other))
    out: list[str] = []
    written: set[tuple[str, str]] = set()
    last = -1
    for line in lines:
        match = _CAPACITOR.match(line)
        if match is None:
            out.append(line)
            continue
        name, a, b, value, rest = match.groups()
        if a in floating or b in floating:
            continue
        key = (a, b) if a < b else (b, a)
        extra = 0.0 if key in written else added.get(key, 0.0)
        written.add(key)
        if extra:
            line = f"{name} {a} {b} {_written(_farads(value) + extra)}{rest}"
        out.append(line)
        last = len(out) - 1
    new = [
        f"Cf{k} {a} {b} {_written(c)}"
        for k, ((a, b), c) in enumerate(
            sorted((key, c) for key, c in added.items() if key not in written)
        )
    ]
    if last < 0:
        last = (
            next(
                (k for k, line in enumerate(out) if line.lower().startswith(".ends")),
                len(out),
            )
            - 1
        )
    out[last + 1 : last + 1] = new
    text = "\n".join(out) + ("\n" if spice.endswith("\n") else "")
    return text, Taken(len(gone), len(added))
