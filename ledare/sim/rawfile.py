# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`RawFileError`, of waveforms that don't parse as ngspice's binary raw
files, by which the sign-off's readings name such a failure: the hot carrier
check's `FAILURES` (ledare/signoff/hot_carriers/channel_readings.py) and the
readings' classes (ledare/signoff/readings.rs, `Class::RawFileError`).
Ledare reads raw files in Rust, by the crate raw_plot of ledare/sim."""

from __future__ import annotations


class RawFileError(ValueError):
    """A raw file that cannot be read."""
