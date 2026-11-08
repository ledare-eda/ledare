"""Ledare's estimate of each MOSFET finger's stress from the length of its
diffusion, for a PDK whose models leave it out: BSIM4's stress form, with
another PDK's coefficients, as a shift of the finger's threshold, a source
in series with its gate, and of its mobility, its instance multiplier, as
ic/ledare/sim/gradient.py shifts a finger under a gradient, naming nothing
inside the PDK's subcircuits.

An extracted netlist gives each finger its SA and SB, how far its active
area runs from its gate's edge on each side (ic/ledare/layout/extraction.py),
which BSIM4 reads where a PDK's cards have the stress (`KU0`, `KVTH0`). Of a
finger of width W and length L, with OD = 1/(SA + L/2) + 1/(SB + L/2) and
OD_ref its value at the reference, SA = SB = SAREF (b4v5temp.c):

    Vth0 += KVTH0 / (1 + WKVTH0 / W) * (OD - OD_ref)
    u0 *= (1 + rho) / (1 + rho_ref),  rho = KU0 / (1 + WKU0 / W) * OD

BSIM4 adds the first to a PMOS card's Vth0, which is negative, so that it
lowers a PMOS finger's |Vth| as it raises an NMOS finger's. The estimate
leaves out the saturation velocity's own factor (`KVSAT`), and the
multiplier scales the finger's charges with its current, as a gradient's
current factor does (see ic/ledare/docs/proposals/done/diffusion_stress.md).
"""

from __future__ import annotations

import math
from collections.abc import Mapping
from dataclasses import dataclass

from ic.ledare.sim.gradient import Polarity

# The SI prefixes that a SPICE number may end in, by their letters, longest
# first.
_PREFIXES = (
    ("meg", 1e6),
    ("t", 1e12),
    ("g", 1e9),
    ("k", 1e3),
    ("m", 1e-3),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
    ("a", 1e-18),
)


@dataclass(frozen=True)
class Coefficients:
    """BSIM4's stress coefficients of one class and polarity, and the
    reference diffusion length against which they shift a finger."""

    # KVTH0, in V m, and KU0, in m.
    kvth0: float
    ku0: float
    # WKVTH0 and WKU0, in m, with WLODVTH and WLODKU0 1 and WLOD 0.
    wkvth0: float
    wku0: float
    # SAREF = SBREF, in m.
    reference: float


def shift(
    coefficients: Coefficients,
    w: float,
    l: float,
    sa: float,
    sb: float,
    scale: float = 1.0,
) -> tuple[float, float]:
    """The rise of the |Vth| of a finger `w` wide and `l` long whose active
    area runs `sa` and `sb` from its gate's edge, all in metres, in volts as
    an NMOS card's Vth0 moves, and the factor of its mobility, with the
    coefficients times `scale`."""
    c = coefficients
    od = 1 / (sa + l / 2) + 1 / (sb + l / 2)
    reference = 2 / (c.reference + l / 2)
    vth = scale * c.kvth0 / (1 + c.wkvth0 / w) * (od - reference)
    ku0 = scale * c.ku0 / (1 + c.wku0 / w)
    return vth, (1 + ku0 * od) / (1 + ku0 * reference)


def _number(text: str) -> float:
    """A SPICE number, with an SI prefix or none."""
    lowered = text.lower()
    for prefix, factor in _PREFIXES:
        if lowered.endswith(prefix) and lowered[: -len(prefix)]:
            try:
                return float(lowered[: -len(prefix)]) * factor
            except ValueError:
                break
    return float(text)


@dataclass(frozen=True)
class _Finger:
    """A finger of an extracted netlist's line that an estimate shifts: its
    words, its cell's polarity and coefficients, its lengths in metres and
    its multiplier."""

    words: list[str]
    polarity: Polarity
    coefficients: Coefficients
    w: float
    l: float
    sa: float
    sb: float
    multiplier: float


def _finger(
    module: str,
    line: str,
    cells: Mapping[str, tuple[Polarity, Coefficients]],
    length_unit_m: float,
) -> _Finger | None:
    """The finger of `line` that an estimate of `cells` shifts, or None: a
    device of one of `cells`, on a line of its own, whose SA and SB are
    above 0 and whose `nf` is 1, as BSIM4 takes the stress. Raises
    ValueError for a device of one of `cells` without its lengths."""
    words = line.split()
    cell = next((w for w in reversed(words) if "=" not in w), "")
    found = cells.get(cell) if len(words) >= 6 and words[0][0].upper() in "XM" else None
    if found is None:
        return None
    params = {
        key.lower(): value
        for key, _, value in (w.partition("=") for w in words if "=" in w)
    }
    try:
        w, l, sa, sb = (
            _number(params[k]) * length_unit_m for k in ("w", "l", "sa", "sb")
        )
    except KeyError as missing:
        raise ValueError(f"{module}: {words[0]} has no {missing}: {line}") from None
    nf = round(_number(params.get("nf", "1")))
    if sa <= 0 or sb <= 0 or nf != 1:
        return None
    multiplier = _number(params["m"]) if "m" in params else 1.0
    return _Finger(words, *found, w, l, sa, sb, multiplier)


def fingers(
    module: str,
    spice: str,
    cells: Mapping[str, tuple[Polarity, Coefficients]],
    length_unit_m: float,
) -> int:
    """How many fingers of extracted module `module`'s SPICE text an
    estimate of `cells` shifts (`stressed`), or would, where a block
    declines it."""
    return sum(
        _finger(module, line, cells, length_unit_m) is not None
        for line in spice.splitlines()
    )


def stressed(
    module: str,
    spice: str,
    cells: Mapping[str, tuple[Polarity, Coefficients]],
    length_unit_m: float,
    scale: float = 1.0,
) -> str:
    """The SPICE text of extracted module `module`, every finger a device
    of its own on one line, with each finger of a cell of `cells` shifted
    by the estimate (`shift`) of its polarity and coefficients, times
    `scale`: a source in series with its gate, which lowers an NMOS finger's
    gate by the rise of its |Vth| or raises a PMOS finger's by it, after its
    line, and its instance multiplier times its mobility's factor. Its
    lengths are in the netlists' unit, `length_unit_m` metres; a finger
    without SA and SB above 0 is as it was, as BSIM4 leaves it. The names
    of the sources and their nodes are of none that the text has, which
    SPICE compares ignoring case, as the netlister's are."""
    taken = {word.lower() for word in spice.split()}

    def unused(name: str) -> str:
        found, index = name, 1
        while found.lower() in taken:
            found, index = f"{name}{index}", index + 1
        taken.add(found.lower())
        return found

    lines: list[str] = []
    for line in spice.splitlines():
        finger = _finger(module, line, cells, length_unit_m)
        if finger is None:
            lines.append(line)
            continue
        words = finger.words
        vth, mobility = shift(
            finger.coefficients, finger.w, finger.l, finger.sa, finger.sb, scale
        )
        rise = vth if finger.polarity == "nmos" else -vth
        d, g, s, b = words[1:5]
        gate = unused(f"{words[0]}_stress_gate")
        source = unused(f"V{words[0]}_stress")
        kept = [w for w in words[5:] if not w.lower().startswith("m=")]
        lines.append(
            " ".join(
                [
                    words[0],
                    d,
                    gate,
                    s,
                    b,
                    *kept,
                    f"m={_written(finger.multiplier * mobility)}",
                ]
            )
        )
        sign = 1.0 if finger.polarity == "nmos" else -1.0
        lines.append(f"{source} {g} {gate} DC {_written(sign * rise)}")
    return "\n".join(lines) + ("\n" if spice.endswith("\n") else "")


def _written(value: float) -> str:
    """A number as SPICE text, which round-trips exactly."""
    if not math.isfinite(value):
        raise ValueError(f"not a finite number: {value}")
    return repr(float(value))
