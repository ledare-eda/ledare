"""Use an imported protobuf's transitive stub."""

from tools.python.typecheck_test import envelope_pb2


def envelope() -> envelope_pb2.Envelope:
    result = envelope_pb2.Envelope()

    result.message.text = "typed"
    return result
