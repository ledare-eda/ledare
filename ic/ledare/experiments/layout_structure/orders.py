"""Compatibility imports for the routing research checkpoint.

New code should depend on //ic/ledare/layout/routing.
"""

from ic.ledare.layout.routing.orders import (
    SpatialOrder as SpatialOrder,
)
from ic.ledare.layout.routing.orders import (
    bottom_to_top as bottom_to_top,
)
from ic.ledare.layout.routing.orders import (
    left_to_right as left_to_right,
)
from ic.ledare.layout.routing.orders import (
    top_to_bottom as top_to_bottom,
)
