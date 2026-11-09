"""The entries of `guideline_declines` with which a block declines a source's
distance to its taps on gf180mcuD, each device with its block's own reason
(`far_sources`).

GF180MCU's 14.3.4 item 3 asks, where a source can't be butted for its body
bias, to "keep minimum distance between source active region and the
substrate-tap active regions", a guideline that states no figure, which the
source's distance to its taps holds (ic/ledare/signoff/
source_taps/source_taps.py): each of a block's own sources off its body no further from
the nearest tap of its region than the rows stack a tap row beside its row.
A block declines a device whose source stands further, each with what
stands between its row and its tap, in its own words, to which
`far_sources` adds that the latch-up tap distance still holds it
(`TAP_DISTANCE`). It holds data and simple composition, as a .bzl file of
blocks' values does (decisions/blocks.md, "A .bzl file of blocks' values
holds data and simple composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

# What still holds a declined source's distance to its taps: the latch-up
# rules' furthest point, which the tap distance's check holds, a rule whose
# shortfall marks a block unfinished (ic/ledare/layout/taps/taps.py).
TAP_DISTANCE = "; GF180MCU's latch-up tap distance (LU.3 and LU.4, DF.13 and DF.14) still holds every point of its diffusion, which tap_distance checks"

def far_sources(declines, entries):
    """A block's guideline declines with its far sources declined.

    `declines` are the block's `guideline_declines` by PDK, to which the
    entries of the source's distance to its taps of its gf180mcuD devices
    are added, each reason with `TAP_DISTANCE`.

    Args:
      declines: The block's other guideline declines, by PDK.
      entries: Each device that the check finds, by its name, with its
        block's own reason, what stands between its row and its tap.

    Returns:
      The guideline declines with the source's distance's entries.
    """
    out = {pdk: dict(checks) for pdk, checks in declines.items()}
    gf180 = dict(out.get("gf180mcuD", {}))
    gf180["source_tap_distance"] = {
        device: {"why": why + TAP_DISTANCE}
        for device, why in entries.items()
    }
    out["gf180mcuD"] = gf180
    return out
