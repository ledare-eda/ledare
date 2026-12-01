# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The routing lowering's results and rows, as records and as messages.

The lowering, which realizes explicit routing on placed native terminals
and obstacles, is the Rust program `lower` (lower.rs), which the drawing
program runs for every request (docs/internal/lowering.md, "Lowering a request"). This
package holds what Python reads of what crosses between them: the native
rows as records of plain values (rows.py) and the results (results.py, the
metric's records and errors in metric.py and the failures' texts in
failures.py), each with its conversions to and from its message
(lowering.proto; messages.py, rows_messages.py). It imports none of
layout.py, techniques.py or the rows' placement.
"""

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
