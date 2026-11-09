"""The entries of `guideline_declines` with which the blocks list the
MOSFETs at their classes' least lengths that the hot carrier check finds
conducting at a high V_DS, against Ledare's rough figures of GF180MCU's
14.1.4.1 a and e (decisions/verification.md, "The hot carrier check"), as
the check's basis is a guideline (`GUIDELINE_CHECKS` in
ic/ledare/listing.bzl).

Each block's BUILD.bazel states its own `_HOT_CARRIERS`, by PDK, each item
as the hot carrier test's failure prints it, "M3: V_DS", with its
`at_most`, two of its tolerances above its ratio, rounded up to a
hundredth (signoff/hot_carriers/hot_carriers_reading.py's `at_most`), and,
of an item whose
least length the block's own sources give a reason for, that reason,
quoted with its file. Every other item says what it is: the least length
as the block draws it, not yet weighed against hot-carrier aging
(`NOT_WEIGHED`). Either way the item stays listed, Not OK, until the block
lengthens the device, or declines or overrides Ledare's estimate with a
reason (proposals/done/pdk_rules.md, G21). It holds data and simple
composition, as a .bzl file of blocks' values does (decisions/blocks.md,
"A .bzl file of blocks' values holds data and simple composition, never
sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

# What an item is where the block's sources give no reason for its least
# length.
NOT_WEIGHED = "least length as drawn, not yet weighed against hot-carrier aging (G21's estimate, 2026-11-05)"

def with_least_lengths(guideline_declines, listed, reasons = {}):
    """A block's `guideline_declines` with its entries for `hot_carriers`.

    Args:
      guideline_declines: The block's other entries, by PDK.
      listed: A block's `_HOT_CARRIERS`: by PDK, each item and its
        `at_most`.
      reasons: By PDK, the items whose least lengths the block's own
        sources give a reason for, each with it, quoted with its file.

    Returns:
      `guideline_declines`, by PDK, with an entry for each item of `listed`
      under `hot_carriers`, with its `at_most` and its reason, or
      `NOT_WEIGHED`.
    """
    found = {pdk: dict(checks) for pdk, checks in guideline_declines.items()}
    for pdk, items in reasons.items():
        for item in items:
            if item not in listed.get(pdk, {}):
                fail("%s's hot carrier reason names %s, which it doesn't list" % (pdk, item))
    for pdk, items in listed.items():
        found.setdefault(pdk, {})["hot_carriers"] = {
            item: {
                "at_most": at_most,
                "why": reasons.get(pdk, {}).get(item, NOT_WEIGHED),
            }
            for item, at_most in items.items()
        }
    return found
