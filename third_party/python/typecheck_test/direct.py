# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Use a directly available protobuf stub."""

from third_party.python.typecheck_test import message_pb2


def message() -> message_pb2.Message:
    return message_pb2.Message(text="typed")
