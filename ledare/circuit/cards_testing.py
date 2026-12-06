# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A body of typed cards of card lines, for tests (as
ledare/circuit/cards_testing.rs gives one in Rust): each line a card's words,
`<name> <net>... <cell or value> [<parameter>=<value>]...`, its element by
its name's letter, R a resistor's, C a capacitor's, X or D a device's. Empty
lines, comment lines (`*`), the `.subckt`, `+` and `.ends` lines and end
comments (` ;`) are left out, so that a test writes a fixture as the netlist
that it would be. No program reads SPICE text so: a module's body is its
typed cards (ledare/circuit/cards.rs)."""

from __future__ import annotations

from ledare.circuit import circuit_pb2


def card(line: str) -> circuit_pb2.Cards.Card:
    """The typed card of `line`, a card's words."""
    words = line.split()
    name = words[0]
    positional = [word for word in words if "=" not in word]
    letter = name[0].upper()
    if letter in "RC":
        if len(positional) != 4 or len(positional) != len(words):
            raise ValueError(
                f"{line}: not two nets and a value, and no parameter, which a "
                "resistor's or a capacitor's typed card can't hold"
            )
        ideal = circuit_pb2.Cards.Ideal(nets=positional[1:3], value=positional[3])
        if letter == "R":
            return circuit_pb2.Cards.Card(name=name, resistor=ideal)
        return circuit_pb2.Cards.Card(name=name, capacitor=ideal)
    if letter in "XD":
        if len(positional) < 2:
            raise ValueError(f"{line}: no device's cell")
        return circuit_pb2.Cards.Card(
            name=name,
            device=circuit_pb2.Cards.Device(
                cell=positional[-1],
                nets=positional[1:-1],
                parameters=[
                    circuit_pb2.Cards.Parameter(name=key, value=value)
                    for key, _, value in (
                        word.partition("=") for word in words if "=" in word
                    )
                ],
            ),
        )
    raise ValueError(f"{line}: no card of a resistor, a capacitor or a device")


def cards(text: str) -> circuit_pb2.Cards:
    """The typed cards of `text`'s card lines, in order."""
    found = circuit_pb2.Cards()
    for raw in text.splitlines():
        line = raw.split(" ;")[0].strip()
        if not line or line.startswith(("*", "+", ".subckt", ".ends")):
            continue
        found.cards.append(card(line))
    return found
