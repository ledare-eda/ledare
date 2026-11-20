"""The routing IR's lowering on placed native geometry, as its clients call
it. The intent query that the inspection reads is assistance.py's
`MatchedNets`.

See docs/lowering.md for the supported boundary.
"""

from ledare.layout.routing.lowered import DrawnGraph as DrawnGraph
from ledare.layout.routing.lowered import lower as lower
from ledare.layout.routing.lowered import objects_of as objects_of
from ledare.layout.routing.lowering import Lack as Lack
from ledare.layout.routing.lowering import Unproven as Unproven
from ledare.layout.routing.lowering.metric import ConstraintError as ConstraintError
from ledare.layout.routing.lowering.metric import (
    UnspecifiedGeometry as UnspecifiedGeometry,
)
from ledare.layout.routing.lowering.rows import Object as Object
