#!/usr/bin/env python3
"""Main figure of the results section: entropy per sample versus how much the cells
move between frames, naive estimate against SP 800-90B.

The x axis is the Brownian step per frame (sigma) rather than Δt/τc: τc is measured
in whole frames, so every fast configuration collapses onto Δt/τc = 1. The measured
τc is annotated at both ends instead.

Usage: python3 scripts/plot.py [out_dir]   (needs matplotlib)
"""
import csv
import re
import sys
from pathlib import Path

import matplotlib.pyplot as plt

out = Path(sys.argv[1] if len(sys.argv) > 1 else "out")
rows = []
for r in csv.DictReader(open(out / "results.csv")):
    m = re.search(r"sigma=([0-9.]+)", r["param"])
    if r["name"].startswith("sweep") and m and r["nist_h_raw8"]:
        rows.append((float(m.group(1)), r))
rows.sort(key=lambda t: t[0])

x = [s for s, _ in rows]
naive = [float(r["naive_h_raw8"]) for _, r in rows]
nist = [float(r["nist_h_raw8"]) for _, r in rows]

BLUE, ORANGE = "#257de0", "#f47230"  # categorical slots 1 and 2
TEXT, MUTED, GRID = "#191919", "#666666", "#e5e5e5"

fig, ax = plt.subplots(figsize=(7, 4.4))
ax.plot(x, naive, "-o", color=BLUE, lw=2, ms=7, mec="white", mew=1.5, zorder=3)
ax.plot(x, nist, "-s", color=ORANGE, lw=2, ms=7, mec="white", mew=1.5, zorder=3)

# Direct labels at the right end instead of a legend
ax.annotate("Naive estimate", (x[-1], naive[-1]), xytext=(8, 0), textcoords="offset points",
            va="center", color=TEXT, fontsize=10)
ax.annotate("SP 800-90B", (x[-1], nist[-1]), xytext=(8, 0), textcoords="offset points",
            va="center", color=TEXT, fontsize=10)

# Measured decorrelation time at both ends
# (record.rs searches lags up to 2,000 frames)
def tau_note(i, ha, dy):
    tau = rows[i][1]["tau_e_frames"]
    text = f"τc = {tau} frame{'s' if tau != '1' else ''}" if tau else "τc > 2,000 frames"
    ax.annotate(text, (x[i], nist[i]), xytext=(0, dy), textcoords="offset points",
                ha=ha, va="center", color=MUTED, fontsize=9)

tau_note(0, "left", 16)
tau_note(len(rows) - 1, "center", -18)

ax.set_xscale("log")
ax.set_xlim(min(x) / 1.5, max(x) * 3.2)
ax.set_ylim(0, max(naive) * 1.15)
ax.set_xlabel("Cell movement per frame (pixels, log scale)", color=TEXT)
ax.set_ylabel("Min-entropy per 8-bit sample (bits)", color=TEXT)
ax.set_title("Estimated entropy vs. how much the cells move between frames",
             color=TEXT, fontsize=11, loc="left")
ax.text(0, -0.2, "Simulated speckle, 1M samples per point. Naive = most common value, assuming independent samples.",
        transform=ax.transAxes, color=MUTED, fontsize=8)

ax.grid(True, which="major", color=GRID, lw=0.8)
ax.set_axisbelow(True)
for side in ("top", "right"):
    ax.spines[side].set_visible(False)
for side in ("left", "bottom"):
    ax.spines[side].set_color("#bdbdbd")
ax.tick_params(colors=MUTED)

fig.tight_layout()
fig.savefig(out / "entropy_vs_movement.png", dpi=200)
print(f"wrote {out / 'entropy_vs_movement.png'}")
