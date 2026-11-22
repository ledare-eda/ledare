"""A length that snaps past 64 bits."""

def layout():
    rules().snap_up(9223372036854775807)
