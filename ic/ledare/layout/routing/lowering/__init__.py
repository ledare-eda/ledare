"""Realize explicit routing on placed native terminals and obstacles.

No topology, layer or obstacle-side search is performed here, but for the
side of a matched device's gate that a shape stands on where a statement of
the same metal keeps the routing off the gates (graph.SameMetal), and where
along a row of them a shape crosses where it covers them alike, which the
metric solve chooses as it chooses a coordinate.
"""

from ic.ledare.layout.routing.lowering.graph_rows import straight_runs as straight_runs
from ic.ledare.layout.routing.lowering.open_orders import order_options as order_options
from ic.ledare.layout.routing.lowering.passes import apply_lowering as apply_lowering
from ic.ledare.layout.routing.lowering.passes import lower as lower
from ic.ledare.layout.routing.lowering.passes import room as room
from ic.ledare.layout.routing.lowering.results import DrawnGraph as DrawnGraph
from ic.ledare.layout.routing.lowering.results import Lack as Lack
from ic.ledare.layout.routing.lowering.results import Relations as Relations
from ic.ledare.layout.routing.lowering.results import Unproven as Unproven
