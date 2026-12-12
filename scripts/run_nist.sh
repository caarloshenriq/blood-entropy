#!/usr/bin/env bash
# Runs the NIST SP 800-90B non IID estimators on every sample file in OUT and writes
# OUT/nist.csv.
#
# Needs ea_non_iid from https://github.com/usnistgov/SP800-90B_EntropyAssessment
# (cd cpp && make non_iid). Point EA_NON_IID at it or put it on PATH.
#
# Usage: scripts/run_nist.sh [out_dir]
set -euo pipefail

OUT="${1:-out}"
EA="${EA_NON_IID:-ea_non_iid}"
command -v "$EA" >/dev/null || {
  echo "ea_non_iid not found (set EA_NON_IID)"
  exit 1
}

CSV="$OUT/nist.csv"
echo "file,bits_per_symbol,samples,h_original,h_bitstring,h_min" >"$CSV"

for f in "$OUT"/*.bin; do
  base=$(basename "$f")
  case "$base" in
  *_raw8.bin) bits=8 ;;
  *) bits=1 ;;
  esac
  samples=$(wc -c <"$f" | tr -d ' ')
  if [ "$samples" -lt 1000000 ]; then
    echo "skip $base: $samples samples (< 1,000,000)" >&2
    echo "$base,$bits,$samples,,," >>"$CSV"
    continue
  fi
  echo "running $base ($bits bit symbols)" >&2
  # The tool expects a relative path.
  log=$(cd "$OUT" && "$EA" -i -a "$base" "$bits" 2>&1)
  h_orig=$(sed -n 's/^H_original: //p' <<<"$log")
  h_bits=$(sed -n 's/^H_bitstring: //p' <<<"$log")
  h_min=$(sed -n 's/^min(H_original, [0-9]* X H_bitstring): //p' <<<"$log")
  h_min="${h_min:-$h_orig}"
  echo "$base,$bits,$samples,$h_orig,$h_bits,$h_min" >>"$CSV"
done

echo "wrote $CSV" >&2
