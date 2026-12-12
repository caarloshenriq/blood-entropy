# blood-entropy

Companion code for the post *Unique Is Not Secret: Biological Entropy Sources for Key Generation*.

It asks one question with numbers: **when you point a camera at blood, how much of the entropy comes from the blood and how much from the camera?** Real cell geometry from a public blood smear dataset drives a physical speckle simulation, a camera model adds sensor noise, and every configuration is measured twice: with a naive estimator and with the NIST SP 800-90B non IID estimators.

> This is a teaching experiment. Nothing here should ever generate a real key.

## Setup with Nix

The flake builds the NIST tool, pins the BCCD dataset and provides Rust and Python:

```sh
nix develop
scripts/run_all.sh
python3 scripts/plot.py out
```

Flakes only see files tracked by git, so in a fresh clone run `git add flake.nix` first.

## Setup without Nix

```sh
# 1. Public blood smear images (MIT license)
git clone https://github.com/Shenggan/BCCD_Dataset.git

# 2. NIST SP 800-90B entropy assessment tool
#    Debian/Ubuntu deps: libbz2-dev libdivsufsort-dev libjsoncpp-dev libssl-dev libmpfr-dev libgmp-dev
git clone https://github.com/usnistgov/SP800-90B_EntropyAssessment.git
make -C SP800-90B_EntropyAssessment/cpp non_iid
export EA_NON_IID=$PWD/SP800-90B_EntropyAssessment/cpp/ea_non_iid

# 3. Everything (a few minutes; the 8 bit NIST runs take ~20 s per file)
scripts/run_all.sh BCCD_Dataset out
python3 scripts/plot.py out   # needs matplotlib
```

Results end up in `out/results.csv` and `out/entropy_vs_dt_tau.png`.

## Configurations

| Post | Command | What changes | Sample order |
|---|---|---|---|
| A | `a` | sensor only, lens capped (run at gain 20 and gain 1) | pixel major |
| B | `b` | one real smear image, photographed again and again | pixel major |
| C | `c` | one static speckle frame, noiseless detector | raster |
| D | `dynamic --sigma 8` | cells move a lot between frames (Δt ≫ τc) | pixel major |
| E | `dynamic --sigma 0.05` | cells barely move (Δt ≪ τc) | pixel major |
| plot | `sweep` | Brownian step from 0.02 to 8 px per frame | pixel major |
| F | `f` | the dataset JPEGs as they are | raster |

*Pixel major* means each sampled pixel's full time series, one pixel after another, so frame to frame correlation sits at lag 1 where the estimators can see it. *Raster* is what a naive pipeline would read off a single image.

Every configuration writes three files (one byte per sample, the format `ea_non_iid` expects):

* `<name>_raw8.bin`: 8 bit pixel values (`ea_non_iid file 8`)
* `<name>_thr1.bin`: 1 bit per pixel, pixel above the frame mean, as in Yoon et al. (`ea_non_iid file 1`)
* `<name>_vn1.bin`: von Neumann over the `thr1` stream. Usually below 1M samples, so the NIST script skips it unless you raise `--samples`.

* `<name>_sha256_raw8.bin`: the 8 bit stream hashed with SHA-256 in 32-byte blocks (`ea_non_iid file 8`)
* `<name>_pool_raw8.bin`: the same, chained like an entropy pool, `state = SHA-256(state || block)` (`ea_non_iid file 8`)

The two hashed files cannot carry more entropy than the raw stream. They exist to show what the NIST tool reports when it is run *after* conditioning, as the papers do.

`f` also writes `<name>_lsb1.bin`, the least significant bit of every JPEG pixel.

## Columns of `results.csv`

| Column | Meaning |
|---|---|
| `naive_h_raw8`, `naive_h_thr1` | most common value estimate assuming IID samples, the estimate from the post's first draft |
| `nist_h_raw8`, `nist_h_thr1`, `nist_h_vn1` | SP 800-90B initial entropy estimate, `min(H_original, bits × H_bitstring)` |
| `lag1_raw8`, `lag1_thr1` | lag 1 Pearson correlation of the stream |
| `tau_e_frames`, `tau50_frames` | frames until the noiseless intensity correlation drops below 1/e and below 0.5 (Yoon et al. use 0.5) |
| `dt_over_tau` | Δt/τc with Δt = one frame, i.e. 1/`tau_e_frames` |
| `vn_rate` | von Neumann output bits per input bit |
| `nist_h_sha256`, `nist_h_pool` | SP 800-90B estimate of the hashed streams (what you would report if you only tested after conditioning) |

`python3 scripts/seed_budget.py out` turns the results into seeds: for a 256-bit seed (320 bits of entropy, per SP 800-90C), how many samples the naive estimate says are enough, how many real bits those samples carry, and how many are actually needed. It writes `out/seed_budget.csv`.

## The model

1. **Cells.** Positions and sizes come from the RBC bounding boxes in BCCD, rescaled so the median cell is `--cell-px` pixels wide. Each layer is a mosaic of real images.
2. **Phase.** Each cell adds φ = (2π/λ)·Δn·t(x, y), with λ = 532 nm (the laser in Yoon et al.), Δn = 1.40 − 1.34 = 0.06 (RBC versus plasma, as used by Popescu et al., *J. Biomed. Opt.* 10, 060503, 2005) and the biconcave thickness profile of Evans and Fung (*Microvasc. Res.* 4, 1972): about 0.8 µm at the center and 2.6 µm at the rim.
3. **Volume.** `--layers` independent layers are stacked by adding their phases. A single smear layer is a weak phase object (at most ~1.8 rad per cell), so it does not produce fully developed speckle; stacking layers stands in for a volumetric sample.
4. **Propagation.** Fraunhofer: I = |FFT2(A·e^{iφ})|² with a fixed circular aperture A. The speckle grain is about 1/(2·`aperture`) pixels; the sampling grid spacing should be at least twice that.
5. **Motion.** Every frame, each cell takes a Brownian step (`--sigma` px) plus an optional drift (`--drift` px). The aperture stays put, so cells entering and leaving it decorrelate the speckle.
6. **Sensor.** Poisson shot noise and dark current, Gaussian read noise, gain, offset and 8 bit quantization.

## A note on the PRNG

The simulation is driven by ChaCha20 seeded with `--seed`. Strictly speaking, every output file has at most 64 bits of entropy: anyone who knows the seed and the code reproduces it bit for bit. What the experiment measures is how much entropy an estimator that does **not** know the model would attribute to each mechanism. That's exactly the gap between "looks random" and "is unpredictable" that the post is about, so keep this in mind when you read the numbers.

## Limitations

* Thin phase screens with single scattering, not the multiple, volumetric scattering of whole blood in a channel.
* The dynamics are modeled, not measured. Absolute numbers depend on the parameters; the experiment shows mechanisms and trends.
* BCCD images are JPEG compressed and processed, which changes exactly the low order bits we care about (configuration F).
* Bounding boxes, not segmentation masks: cells are ellipses, and overlapping boxes add their phases.

## License

Code: choose before publishing. Dataset: BCCD, MIT license, © Shenggan and contributors.
