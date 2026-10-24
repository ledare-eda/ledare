"""An alternative layout's pictures, for the edit check's tests of
``imported`` (testing_test.py, ImportedTest): its own BASE, narrower than
the default's of that name, with the default's TOP drawn over it
(edits_fixture_default.py).
"""

from ic.ledare.layout.routing.pictures import Picture, overlay, parse
from ic.ledare.layout.routing.pictures.edits_fixture_default import TOP

BASE = """
   A  B
x  *--*
   |  |
y  *--*
"""


def routing() -> Picture:
    return overlay(parse(BASE), parse(TOP))
