"""Realize explicit routing on placed native terminals and obstacles.

No topology, layer or obstacle-side search is performed here, but for the
side of a matched device's gate that a shape stands on where a statement of
the same metal keeps the routing off the gates (graph.SameMetal), and where
along a row of them a shape crosses where it covers them alike, which the
metric solve chooses as it chooses a coordinate.

The lowering is a pure function from data to data (decisions/
authored_routing.md, "The lowering is a pure function from data to data,
..."): its entries read a request of plain values (request.py, the rows'
rows.py) and return plain values: the first request (`first`), the drawing
(`drawing`), the room of a failed lowering (`room_of`) and the room that a
request needs (`needed_room`). Their caller's side, which builds the
requests from a snapshot of a layout and applies what they drew, is
``routing.lowered``'s: this library imports none of it, nor layout.py,
techniques.py or the rows' placement (imports_test.py).
"""

from ic.ledare.layout.routing.lowering.graph_rows import straight_runs as straight_runs
from ic.ledare.layout.routing.lowering.open_orders import order_options as order_options
from ic.ledare.layout.routing.lowering.passes import drawing as drawing
from ic.ledare.layout.routing.lowering.passes import first as first
from ic.ledare.layout.routing.lowering.passes import needed_room as needed_room
from ic.ledare.layout.routing.lowering.passes import room_of as room_of
from ic.ledare.layout.routing.lowering.request import Circuit as Circuit
from ic.ledare.layout.routing.lowering.request import Drawing as Drawing
from ic.ledare.layout.routing.lowering.request import Placed as Placed
from ic.ledare.layout.routing.lowering.request import Request as Request
from ic.ledare.layout.routing.lowering.request import RoomRequest as RoomRequest
from ic.ledare.layout.routing.lowering.results import Decision as Decision
from ic.ledare.layout.routing.lowering.results import Discovery as Discovery
from ic.ledare.layout.routing.lowering.results import Drawn as Drawn
from ic.ledare.layout.routing.lowering.results import Found as Found
from ic.ledare.layout.routing.lowering.results import Lack as Lack
from ic.ledare.layout.routing.lowering.results import Unproven as Unproven
from ic.ledare.layout.routing.lowering.rows import Contact as Contact
from ic.ledare.layout.routing.lowering.rows import Frame as Frame
from ic.ledare.layout.routing.lowering.rows import Object as Object
from ic.ledare.layout.routing.lowering.rows import Row as Row
from ic.ledare.layout.routing.lowering.rows import Rows as Rows
