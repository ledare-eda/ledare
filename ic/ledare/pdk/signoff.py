"""A PDK's answers to every hazard of the catalogue (`Signoff` in
ic/ledare/pdk/signoff.proto): its descriptor's, which every program that
draws or simulates loads (`IN_DESCRIPTOR` in pdk.py), with its sign-off
file's, `<name>_signoff.textproto`, which only a target that depends on
`//ic/ledare/pdk:<name>_signoff` has, compiled as the descriptor is
(BUILD.bazel). For the checks and tests that read them: a program that
draws or simulates imports neither this module nor signoff.proto's
messages, so that an edit of a sign-off answer, or a new hazard, reruns none
of them (decisions/pdks_and_tools.md, "A sign-off answer is in a file that
only its readers load, ...").
"""

from __future__ import annotations

import functools
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2, signoff_pb2


def whole(descriptor: pdk_pb2.Pdk, answers: signoff_pb2.Signoff) -> signoff_pb2.Signoff:
    """The catalogue of `descriptor`'s PDK: its descriptor's answers
    (`IN_DESCRIPTOR`) with `answers`, its sign-off file's. Raises PdkError
    where the sign-off file answers a hazard that the descriptor holds, as
    no program that draws or simulates would read it there; the descriptor
    can hold no other (`DescriptorSignoff` in pdk.proto)."""
    misplaced = [
        f"{descriptor.name}_signoff.textproto answers {field.name}, which "
        f"programs that draw or simulate read: answer it in "
        f"{descriptor.name}.textproto"
        for field, _ in answers.ListFields()
        if field.name in pdk_lib.IN_DESCRIPTOR
    ]
    if misplaced:
        raise pdk_lib.PdkError("; ".join(misplaced))
    found = signoff_pb2.Signoff()
    for field, answer in descriptor.signoff.ListFields():
        getattr(found, field.name).CopyFrom(answer)
    found.MergeFrom(answers)
    return found


@functools.cache
def _file(name: str) -> signoff_pb2.Signoff:
    path = f"_main/ic/ledare/pdk/{name}_signoff.binpb"
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path}, compiled from ic/ledare/pdk/{name}_signoff.textproto, is "
            f"not in the runfiles; {name}'s sign-off file is "
            f"//ic/ledare/pdk:{name}_signoff's"
        )
    return signoff_pb2.Signoff.FromString(Path(located).read_bytes())


def load(pdk: pdk_lib.Pdk) -> signoff_pb2.Signoff:
    """`pdk`'s answers to every hazard of the catalogue: its descriptor's,
    which every program loads, and its sign-off file's, which only a target
    that depends on `//ic/ledare/pdk:<name>_signoff` has (`whole`). For the
    checks and tests that read them: a program that draws or simulates
    reads only the descriptor's, `pdk.descriptor.signoff`."""
    return whole(pdk.descriptor, _file(pdk.name))
