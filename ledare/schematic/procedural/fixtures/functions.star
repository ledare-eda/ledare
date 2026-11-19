"""Declarations in functions of the script's: each at its call, and the
calls that made it after `via`, the innermost first."""

def unit(name, a, b):
    capacitor(name, "mim", a = a, b = b, w = 5000, l = 5000)

def pair(prefix):
    unit(prefix + "P", "top", "bp")
    unit(prefix + "N", "top", "bn")

def nested():
    pair("D")

ports([out("top"), inp("bp"), inp("bn")])

pair("C")
nested()
match = lambda members: intent.precise_match(members)
match(["CP", "CN", "DP", "DN"])
intent.symmetric("CP", "CN")
