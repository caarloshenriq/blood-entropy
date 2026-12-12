#!/usr/bin/env python3
"""Joins OUT/summary.csv (our quick statistics) with OUT/nist.csv (SP 800-90B) into
OUT/results.csv: one row per configuration, naive and NIST estimates side by side.

Usage: python3 scripts/merge.py [out_dir]
"""
import csv
import sys
from pathlib import Path

out = Path(sys.argv[1] if len(sys.argv) > 1 else "out")
summary = list(csv.DictReader(open(out / "summary.csv")))
nist = {r["file"]: r for r in csv.DictReader(open(out / "nist.csv"))}


def h(name, suffix):
    r = nist.get(f"{name}_{suffix}.bin")
    return r["h_min"] if r else ""


fields = [
    "name", "config", "param", "samples",
    "naive_h_raw8", "nist_h_raw8",
    "naive_h_thr1", "nist_h_thr1",
    "nist_h_vn1", "vn_rate", "nist_h_sha256", "nist_h_pool",
    "lag1_raw8", "lag1_thr1",
    "tau_e_frames", "tau50_frames", "dt_over_tau",
]
with open(out / "results.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=fields)
    w.writeheader()
    for r in summary:
        tau = r["tau_e_frames"]
        w.writerow({
            **{k: r[k] for k in fields if k in r},
            "nist_h_raw8": h(r["name"], "raw8"),
            "nist_h_thr1": h(r["name"], "thr1"),
            "nist_h_vn1": h(r["name"], "vn1"),
            "nist_h_sha256": h(r["name"], "sha256_raw8"),
            "nist_h_pool": h(r["name"], "pool_raw8"),
            # Δt is one frame, so Δt/τc = 1/τc (in frames). Empty if τc was not reached.
            "dt_over_tau": f"{1 / float(tau):.4f}" if tau else "",
        })

print(f"wrote {out / 'results.csv'}")
