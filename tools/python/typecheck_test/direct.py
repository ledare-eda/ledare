"""Use a directly available protobuf stub."""

from tools.python.typecheck_test import message_pb2


def message() -> message_pb2.Message:
    return message_pb2.Message(text="typed")
