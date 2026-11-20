"""Parameters whose length is no whole number of nm: `p()`'s first call
fails at its place, naming the field's path."""

ports([inp("a")])

def width():
    return p().unit_width

w = width()
