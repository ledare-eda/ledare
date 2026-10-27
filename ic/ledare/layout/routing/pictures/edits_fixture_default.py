"""A default layout's pictures, for the edit check's tests of ``imported``
(testing_test.py, ImportedTest) and of ``only`` (OnlyTest): BASE, with TOP
drawn over it, which the alternative's file draws over its own picture
(edits_fixture_alternative.py).
"""

from ic.ledare.layout.routing.pictures import Picture, overlay, parse

BASE = """
   A     B
x  *-----*
   |     |
y  *-----*
"""

# A column right of BASE's column B, from the top edge to the bottom one.
TOP = """
x         ^
          |
y         v
"""


def routing() -> Picture:
    return overlay(parse(BASE), parse(TOP))
