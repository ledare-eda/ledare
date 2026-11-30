# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Compile a PDK's ledger to the table of output kinds that the runner reads.

Usage: output_kinds <rules.txtpb> <output_kinds.binpb>

The runner copies each reported output's kind, purposes, title and guideline
ID from the ledger. It reads them from this table, which the build writes,
rather than parsing the ledger's text at each run; an edit of the ledger
that changes none of them writes the same bytes, so that no check reruns.
"""

from __future__ import annotations

import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from third_party.drc import output_kinds_pb2, rules_pb2


def kinds(ledger: rules_pb2.RuleLedger) -> output_kinds_pb2.OutputKinds:
    """Classify the ledger's deck outputs.

    Several ledger entries can cite one output. A mandatory rule takes
    precedence if one output serves both kinds; otherwise purposes are
    collected across the cited guideline entries. Every reading that cites
    an output gives it the same title and guideline ID
    (`ledger.validate_entries`); the last one's is kept.
    """
    found: dict[tuple[str, str], set[rules_pb2.RuleKind]] = {}
    purposes: dict[tuple[str, str], set[rules_pb2.GuidelinePurpose]] = {}
    titles: dict[tuple[str, str], tuple[str, str]] = {}
    for entry in ledger.rules:
        for deck in entry.decks:
            for output in deck.outputs:
                key = (deck.deck, output.name)
                found.setdefault(key, set()).add(entry.kind)
                titles[key] = (deck.title, output.guideline)
                if entry.kind == rules_pb2.guideline:
                    purposes.setdefault(key, set()).update(entry.purposes)
    table = output_kinds_pb2.OutputKinds()
    for (deck, name), values in sorted(found.items()):
        rule = rules_pb2.rule in values
        title, guideline = titles[(deck, name)]
        table.outputs.add(
            deck=deck,
            name=name,
            kind=rules_pb2.rule if rule else rules_pb2.guideline,
            purposes=[] if rule else sorted(purposes[(deck, name)]),
            title=title,
            guideline=guideline,
        )
    return table


def main(argv: Sequence[str]) -> int:
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    source, output = map(Path, argv)
    try:
        ledger = text_format.Parse(source.read_text(), rules_pb2.RuleLedger())
    except text_format.ParseError as error:
        # The error gives the line and column; a reader edits the textproto.
        print(f"{source}:{error}", file=sys.stderr)
        return 1
    output.write_bytes(kinds(ledger).SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
