"""Compatibility imports for the routing research checkpoint.

New code should depend on //ic/ledare/layout/routing.
"""

from ic.ledare.layout.routing.graph import (
    AccessBound as AccessBound,
)
from ic.ledare.layout.routing.graph import (
    Correspondence as Correspondence,
)
from ic.ledare.layout.routing.graph import (
    Direction as Direction,
)
from ic.ledare.layout.routing.graph import (
    Export as Export,
)
from ic.ledare.layout.routing.graph import (
    Graph as Graph,
)
from ic.ledare.layout.routing.graph import (
    Junction as Junction,
)
from ic.ledare.layout.routing.graph import (
    Leg as Leg,
)
from ic.ledare.layout.routing.graph import (
    NativeAccess as NativeAccess,
)
from ic.ledare.layout.routing.graph import (
    Node as Node,
)
from ic.ledare.layout.routing.graph import (
    Path as Path,
)
from ic.ledare.layout.routing.graph import (
    Pin as Pin,
)
from ic.ledare.layout.routing.graph import (
    Segment as Segment,
)
from ic.ledare.layout.routing.graph import (
    Via as Via,
)
from ic.ledare.layout.routing.graph import (
    path as path,
)
from ic.ledare.layout.routing.lowering import (
    DrawnGraph as DrawnGraph,
)
from ic.ledare.layout.routing.lowering import (
    lower as lower,
)
from ic.ledare.layout.routing.lowering import (
    straight_runs as straight_runs,
)
from ic.ledare.layout.routing.lowering.constraints import Constraints as Constraints
from ic.ledare.layout.routing.lowering.constraints import Edge as Edge
from ic.ledare.layout.routing.lowering.metric import ConstraintError as ConstraintError
from ic.ledare.layout.routing.lowering.metric import (
    UnspecifiedGeometry as UnspecifiedGeometry,
)
from ic.ledare.layout.routing.lowering.placing import Expr as Expr
from ic.ledare.layout.routing.lowering.placing import Footprint as Footprint
from ic.ledare.layout.routing.lowering.placing import at as at
from ic.ledare.layout.routing.lowering.placing import fixed as fixed
from ic.ledare.layout.routing.lowering.proofs import (
    _check_separation as _check_separation,
)
from ic.ledare.layout.routing.lowering.proofs import proven as proven
from ic.ledare.layout.routing.lowering.proofs import separated as separated
