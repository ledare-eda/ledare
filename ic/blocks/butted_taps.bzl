"""The entries of `guideline_declines` with which a block declines butted
taps on gf180mcuD, each device with its block's own reason (`unbutted`).

GF180MCU's LU.8 and its 14.3.4 item 3 ask for a tap butted against a source
on its body's net wherever possible, guidelines that state no figure, which
the butted taps' check holds (ic/ledare/signoff/butted_taps/butted_taps.py): each
of a block's own devices at a row's outer end whose source is on its body's
net, where the rows can butt a tap (`row(..., butted=True)`). A block butts
the rows where that costs its cell nothing, and declines the others, each
with what G3 found in that block (proposals/done/pdk_rules.md, G3): the area
that butting cost, measured, or what in its rows stands in the way, as a
butted row stands beside no row of its implant nor another butted row
(decisions/rows.md, "A row states its butted taps, ..."). It holds data
and simple composition, as a .bzl file of blocks' values does
(decisions/blocks.md, "A .bzl file of blocks' values holds data and simple
composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

def unbutted(declines, entries):
    """A block's guideline declines with its butted taps declined.

    `declines` are the block's `guideline_declines` by PDK, to which the
    butted taps' `entries` of its gf180mcuD devices are added.

    Args:
      declines: The block's other guideline declines, by PDK.
      entries: Each device that the butted taps' check finds, by its name,
        with its block's own reason, {"why": ...}.

    Returns:
      The guideline declines with the butted taps' entries.
    """
    out = {pdk: dict(checks) for pdk, checks in declines.items()}
    gf180 = dict(out.get("gf180mcuD", {}))
    gf180["butted_taps"] = dict(entries)
    out["gf180mcuD"] = gf180
    return out
