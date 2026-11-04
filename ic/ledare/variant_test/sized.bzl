"""What the sized block's targets state alike: the block and its variants
in this package and in ./elsewhere."""

load("//ic/ledare:users.bzl", "USERS")

visibility(USERS)

# Why each target's electromigration and voltage tests check nothing, which its
# `unchecked` says: the sized block's spec declares no DC state and no
# activity, and the opt-out is each use's own.
NOTHING_TO_READ = "a fixture of variants, which simulates nothing: its spec declares no DC state and no activity"
