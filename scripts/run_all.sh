#!/usr/bin/env bash
# Generates every configuration of section 7.2 of the post, then runs the NIST tool.
#
# Usage: scripts/run_all.sh [path/to/BCCD_Dataset] [out_dir]
# Inside `nix develop`, the dataset path defaults to $BCCD_DATASET.
set -euo pipefail

DATASET="${1:-${BCCD_DATASET:-BCCD_Dataset}}"
OUT="${2:-out}"
SEED="${SEED:-1}"

cargo build --release
BIN=./target/release/blood-entropy
COMMON=(--dataset "$DATASET" --out "$OUT" --seed "$SEED")

rm -rf "$OUT"

# A: sensor only, lens capped. Low gain (typical 8 bit setting) and high gain.
"$BIN" "${COMMON[@]}" --name a_gain20 a
"$BIN" "${COMMON[@]}" --name a_gain1 a --gain 1 --dark-e 100

# B: the same smear photographed over and over.
"$BIN" "${COMMON[@]}" --name b b

# C: one static speckle frame, noiseless detector, every pixel of a large grid in
#    raster order. n=2048 keeps the speckle grain at 4 px while giving ~1M samples.
"$BIN" "${COMMON[@]}" --name c c --n 2048 --spacing 1 --r-min 48 --r-max 0.29

# D: dynamic speckle, cells move a lot between frames (Δt ≫ τc).
"$BIN" "${COMMON[@]}" --name d dynamic --sigma 8

# E: dynamic speckle, cells barely move between frames (Δt ≪ τc).
"$BIN" "${COMMON[@]}" --name e dynamic --sigma 0.05

# Sweep of the Brownian step, for the entropy versus Δt/τc plot.
"$BIN" "${COMMON[@]}" --name sweep sweep

# F: the dataset JPEGs as they are.
"$BIN" "${COMMON[@]}" --name f f

scripts/run_nist.sh "$OUT"
python3 scripts/merge.py "$OUT"
