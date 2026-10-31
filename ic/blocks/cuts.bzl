"""The reason with which a block lists the redundant cuts that a matched
transistor's gate head leaves room for (proposals/done/signoff.md, step 8c).

On gf180mcuD the rows enclose a matched transistor's head contacts by
0.12 um of m1 on every side (CO.6iii; decisions/rows.md, "A matched
device's contacts are enclosed by the PDK's figure on every side, ..."),
so a head of one contact row is 0.46 um tall where it was 0.26 um. A
picture's access to the gate lands its via1 within that pad, under the m2
track that it joins, and where the track runs along the pad they have room
for a second via1 beside the first, which the redundant cuts' check finds
(decisions/verification.md, "The redundant cuts hold each connection by one
cut ..."); the lowering draws a contact's via as one cut, in its lane
(pictures.md, "Techniques", `width`), so no picture can ask for the second.
A step of the lowering that draws as many cuts as fit at a contact's via,
a follow-up to !308 that the user asked for on 2026-10-31, will draw them,
and remove these entries.
It holds data and simple composition, as a .bzl file of blocks' values does
(decisions/blocks.md, "A .bzl file of blocks' values holds data and simple
composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

SECOND_VIA1 = "a gate access's via1 within a matched head's m1 pad, 0.46 um tall to enclose its contacts by 0.12 um on every side (CO.6iii), under the m2 track that it joins, with room for a second via1 beside it, which the lowering doesn't draw: it draws a contact's via as one cut (ic/blocks/cuts.bzl)"

def second_via1(nets):
    """The redundant cuts' entries of `nets`, each `SECOND_VIA1`'s.

    Each net is a gate's whose access lands one via1 in a matched head's pad
    with room for two, its item "<net>: via1".
    """
    return {net + ": via1": {"why": SECOND_VIA1} for net in nets}
