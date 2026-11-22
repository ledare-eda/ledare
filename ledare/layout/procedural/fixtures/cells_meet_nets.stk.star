"""A meet of two sets of different nets."""

def layout():
    """The refused statement."""
    comparator = cells("comparator", "XC")
    arrays = cells("arrays", "XP | XN", mirrored = ["XP"])
    meet(contact_set("comparator", "topp"), contact_set(left("arrays"), "vss"))
