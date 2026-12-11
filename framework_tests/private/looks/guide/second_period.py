# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reads the look `second_period`'s tables: for each call, when the outputs
part by half the supply after the clock rises, and the energy drawn from the
supply over the period, beside the type's figures of the same cycle. Both
read along the time axis, which a column can't: a script's to do."""

import sys

import numpy as np
import pyarrow.compute as pc

from ledare.spec.look.tables import open_tables

tables = open_tables(sys.argv[1])
figures = tables.figures
for call in tables.calls.to_pylist():
    for row, plot in tables.plots_of(call["query"], call["call"]):
        if plot is None:
            continue
        time = plot["time"].to_numpy()
        vod = plot["v(outp)"].to_numpy() - plot["v(outn)"].to_numpy()
        vdd = plot["v(vdd)"].to_numpy()
        clk = plot["v(clk)"].to_numpy()
        # The supply's current is into its positive terminal: negative while
        # it sources.
        power = -vdd * plot["i(VDD)"].to_numpy()
        energy = np.trapz(power, time)
        # The clock's rising edge within the period: it is still high at
        # the period's start, as the last period's evaluation ends there.
        rising = np.flatnonzero((clk[:-1] <= vdd[:-1] / 2) & (clk[1:] > vdd[1:] / 2))
        rose = time[rising[0] + 1]
        parted = time[np.argmax((time > rose) & (np.abs(vod) > vdd / 2))]
        # The type's figures of the period's cycle, the second, cycles[1].
        own = figures.filter(pc.equal(figures["call"], call["call"]))
        decision_time = own.filter(pc.equal(own["field"], "cycles[1].decision_time"))
        print(
            call["call"],
            f"parted {(parted - rose) * 1e12:.1f} ps after the clock rose;",
            f"the type's decision time {decision_time['value'][0].as_py() * 1e12:.1f} ps;",
            f"{energy * 1e15:.1f} fJ drawn over {row['rows']} rows",
        )
