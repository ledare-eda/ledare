"""The routing lowering's requests and results, as records and as messages.

The lowering, which realizes explicit routing on placed native terminals
and obstacles, is the Rust program `lower` (lower.rs), which
``routing.lowered`` runs for every request (lowering.md, "Lowering a
request"). This package holds what crosses between them: the requests as
records of plain values (request.py, the rows' rows.py) and the results
(results.py, the metric's records and errors in metric.py and the
failures' texts in failures.py), each with its conversions to and from its
message (lowering.proto; messages.py, rows_messages.py). Their caller's
side, which builds the requests from a snapshot of a layout and applies
what they drew, is ``routing.lowered``'s: this package imports none of it,
nor layout.py, techniques.py or the rows' placement.
"""

from ledare.layout.routing.lowering.request import Circuit as Circuit
from ledare.layout.routing.lowering.request import Drawing as Drawing
from ledare.layout.routing.lowering.request import Placed as Placed
from ledare.layout.routing.lowering.request import Request as Request
from ledare.layout.routing.lowering.request import RoomRequest as RoomRequest
from ledare.layout.routing.lowering.results import Decision as Decision
from ledare.layout.routing.lowering.results import Discovery as Discovery
from ledare.layout.routing.lowering.results import Drawn as Drawn
from ledare.layout.routing.lowering.results import Found as Found
from ledare.layout.routing.lowering.results import Lack as Lack
from ledare.layout.routing.lowering.results import Unproven as Unproven
from ledare.layout.routing.lowering.rows import Contact as Contact
from ledare.layout.routing.lowering.rows import Frame as Frame
from ledare.layout.routing.lowering.rows import Object as Object
from ledare.layout.routing.lowering.rows import Row as Row
from ledare.layout.routing.lowering.rows import Rows as Rows
