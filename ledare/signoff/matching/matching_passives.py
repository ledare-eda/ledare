"""The matching check's rules as they hold a group of PDK resistors or of
MIM capacitors, measured from their units, a resistor's strips and a
capacitor's top plates (signoff/passive_units.py), where those of a group
of transistors measure fingers: the crate `matching_measures`'s
(passives.rs, and, for the rules that read the units' places alone, the
distance, interdigitation, common centroid, dispersion, compactness and
the metal over them, matching_measures.rs, as for fingers), through
matching's extension, which `measure` calls. Which group of strips isn't
checked (`unmeasured`) is read here, before any is measured.

* unit devices: every unit of every member drawn one size, W x L, as
  drawn; and every strip with as many cuts in each head, so that the
  heads' resistance is alike;
* gate direction: every strip's current runs one way;
* same well: one connected n-well under every strip or none under any,
  none across a well's edge, as GF180MCU's MP.13 asks of matched pairs,
  measured as a finger's channel is (matching_measures.py's
  `same_well`);
* current direction: every member has the same fraction of its strips
  with its terminal a below (on the left, for a strip along x), a
  schematic naming, as a transistor's source is;
* dummies: every unit of every member has an identical unit beside it,
  of any device, the group's own, a dummy (both ends on one net) or
  another, aligned with it, on each side across its current (a strip's
  two long sides; a plate's four), as near as the group's widest gap
  between its own facing units there, or, where none faces another, on
  any side, a reach of Ledare's own: so that each is etched as an inner
  one is, as MP.4 asks of "one row of identical dummy devices";
* non-minimum size: each unit's width and length at least the PDK's
  multiple of its class's least (`ResistorClass.min_width_nm`, ...,
  `CapacitorClass.min_length_nm`), as the descriptor states it: of a
  resistor class of one width, that one, its least, whatever other
  widths the PDK publishes in other classes.

Where a rule guards against what a kind of device doesn't have, it holds
the group by saying why (`MatchingRule.inapplicable`): the same diffusion
lengths and well edges, BSIM4's stress and well proximity of a channel,
of a strip of the gate's conductor, by its layout's head layer, or of a
plate; and, of a plate, the gate and current directions, as it carries
no current along it, the same well, as it is metal, with no well of its
own, and no MIM above, as its members are MIMs. A group of strips of
another conductor that asks for the first two isn't checked
(`unmeasured`), as no rule measures them on a strip.
"""

from __future__ import annotations

from collections.abc import Collection, Sequence

from ledare.circuit import circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.matching.matching_measures import (
    Crossed,
    Measured,
    Parts,
    Sizes,
    by_the_crate,
)
from ledare.signoff.matching.matching_rules import in_words
from ledare.signoff.passive_units import Kind

# The conductor of a MOSFET's gate, as fingers.py reads it: a strip of it,
# as a resistor layout draws one with its heads on it, stands over field
# oxide, beside no diffusion and in no channel's well.
GATE = "poly"

# The rules that weigh a channel's diffusion and the wells near it, as
# BSIM4's stress and well proximity do: they don't apply to a strip of the
# gate's conductor, nor to a plate; a strip of another conductor, as a
# diffusion's or a well's, has them, and no rule measures them on a strip.
CHANNEL = ("same diffusion lengths", "same well edges")


def unmeasured(kind: str, heads: Collection[str], rules: Collection[str]) -> str:
    """Why a group of `kind`, of strips whose heads are on the layers
    `heads`, as its resistor layouts draw them, isn't checked: its strips
    of another conductor than the gate's ask for a rule of `CHANNEL`,
    which none measures on a strip; "" where it is checked."""
    others = sorted(head for head in heads if head != GATE)
    asked = [rule for rule in CHANNEL if rule in rules]
    if kind != "resistor" or not others or not asked:
        return ""
    return (
        f"its members are resistors of {in_words(others)}, whose "
        f"{in_words(asked)} no rule measures on a strip"
    )


def measure(
    measured: Measured,
    path: str,
    module: circuit_pb2.Module,
    names: Sequence[str],
    kind: Kind,
    rules: Sequence[str],
    related: frozenset[str],
    sizes: Sizes | None,
) -> tuple[dict[str, matching_report_pb2.MatchingRule], dict[str, Parts]]:
    """`rules` of the group of resistors or capacitors, of `kind`, `names`
    of `module`, of the cell placed at `path` in `measured`, as
    matching_measures.py's `measure` measures a group of transistors' (the
    crate's, `by_the_crate`): by its units, the same metal and no MIM above
    measured on the layers above them alone, every metal over a strip and
    those above its top plate over a plate, and no unrelated conductors on
    every conductor over or under them; `related` the members of the groups
    that share a member with it."""
    devices: dict[str, circuit_pb2.PdkResistor | circuit_pb2.PdkCapacitor] = {
        d.name: d.pdk_resistor if kind == "resistor" else d.pdk_capacitor
        for d in module.netlist.devices
        if (which := circuit_devices.which(d)) is not None
        and circuit_devices.KINDS[which].unit_passive
    }
    members: list[Crossed] = []
    for name in names:
        device = devices[name]
        nets = [device.a, device.b]
        if isinstance(device, circuit_pb2.PdkResistor):
            nets.append(device.body)
        members.append(
            (
                name,
                [measured.net(path, net) for net in nets],
                device.device_class,
                0,
            )
        )
    return by_the_crate(
        measured,
        path,
        kind,
        members,
        rules,
        related,
        sizes,
        lambda: {
            name: {t: getattr(devices[name], t) for t in ("a", "b")} for name in names
        },
        "strip" if kind == "resistor" else "plate",
    )
