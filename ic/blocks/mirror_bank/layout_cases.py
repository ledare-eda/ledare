"""Physical parameter probes; electrical qualification uses the retained sweeps."""

from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare import parameters

CASES = (
    ("base", ""),
    ("width3p6", "unit { w { um: 3.6 } }"),
    ("width4p4", "unit { w { um: 4.4 } }"),
    ("length7p2", "unit { l { um: 7.2 } }"),
    ("length8p8", "unit { l { um: 8.8 } }"),
)


def params(name: str, changes: str = "") -> MirrorBankParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/mirror_bank/params/{name}.textproto")
    assert path is not None
    p = parameters.parse(Path(path).read_text(), MirrorBankParams)
    text_format.Merge(changes, p)
    return p
