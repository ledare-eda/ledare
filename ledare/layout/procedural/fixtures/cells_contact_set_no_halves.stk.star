"""A half of a row of cells that has no axis."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    contact_set(left("comparator"), "topp")
