"""A row of cells excluded from the fill twice."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    exclude_fill("arrays", why = "the arrays")
    exclude_fill("comparator", "arrays", why = "again")
