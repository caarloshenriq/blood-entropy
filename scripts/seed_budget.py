#!/usr/bin/env python3
"""Translates the results into seeds: how many samples each configuration needs for a
256-bit seed, and how much real entropy you would get by trusting the naive estimate.

Target: SP 800-90C asks for n + 64 bits of entropy into an approved conditioning
function to get n bits of full entropy, so 320 bits for a 256-bit seed.

Usage: python3 scripts/seed_budget.py [out_dir] [target_bits]
Writes OUT/seed_budget.csv and prints a Markdown table.
"""
import csv
import math
import sys
from pathlib import Path

out = Path(sys.argv[1] if len(sys.argv) > 1 else "out")
target = int(sys.argv[2]) if len(sys.argv) > 2 else 256 + 64

rows = []
for r in csv.DictReader(open(out / "results.csv")):
    if not (r["naive_h_raw8"] and r["nist_h_raw8"]):
        continue
    naive, nist = float(r["naive_h_raw8"]), float(r["nist_h_raw8"])
    if naive <= 0 or nist <= 0:
        continue
    naive_n = math.ceil(target / naive)  # samples the naive estimate says are enough
    rows.append({
        "name": r["name"],
        "config": r["config"],
        "param": r["param"],
        "naive_h": f"{naive:.4f}",
        "nist_h": f"{nist:.4f}",
        "nist_h_after_sha256": r.get("nist_h_sha256", ""),
        "nist_h_after_pool": r.get("nist_h_pool", ""),
        "samples_naive_says": naive_n,
        "real_bits_in_those": f"{naive_n * nist:.1f}",
        "samples_needed": math.ceil(target / nist),
    })

with open(out / "seed_budget.csv", "w", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0]))
    w.writeheader()
    w.writerows(rows)

print(f"Target: {target} bits of min-entropy\n")
print("| Config | Naive says enough | Real bits in those | Samples needed | NIST after SHA-256 | NIST after pool |")
print("|---|---|---|---|---|---|")
for r in rows:
    print(f"| {r['name']} | {r['samples_naive_says']} | {r['real_bits_in_those']} | "
          f"{r['samples_needed']} | {r['nist_h_after_sha256'] or '-'} | {r['nist_h_after_pool'] or '-'} |")
print(f"\nwrote {out / 'seed_budget.csv'}")
