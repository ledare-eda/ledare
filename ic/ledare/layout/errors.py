"""The error of a layout that its schematic or PDK doesn't allow, which
`Layout` raises (layout.py re-exports it), and the routing IR and the
lowering, which read it here, apart from layout.py."""


class LayoutError(ValueError):
    """A layout generator did something its schematic or PDK doesn't allow,
    or its layout doesn't connect as the schematic says."""
