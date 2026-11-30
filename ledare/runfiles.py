# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Runfiles paths for files owned by Ledare."""

from ledare._runfiles_repo import REPOSITORY


def own_path(path: str) -> str:
    """The runfiles path for a file owned by Ledare's repository."""
    return f"{REPOSITORY}/{path}"
