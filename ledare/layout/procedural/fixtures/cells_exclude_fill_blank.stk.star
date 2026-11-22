"""An `exclude_fill` whose reason is blank."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    exclude_fill("arrays", why = " ")
