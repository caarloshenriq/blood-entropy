//! blood-entropy: entropy experiments with public blood smear images and simulated
//! laser speckle. Companion code for the post "Unique Is Not Secret".
//!
//! Configurations (see README):
//!   a        sensor only, lens capped
//!   b        static smear photographed repeatedly (scene + sensor noise)
//!   c        one static speckle frame, noiseless detector (geometry only)
//!   dynamic  moving cells, speckle + sensor (D and E are two parameter choices)
//!   sweep    dynamic over a list of Brownian step sizes, for the τc plot
//!   f        dataset JPEGs as they are

mod dataset;
mod optics;
mod rbc;
mod record;
mod sensor;

use anyhow::{ensure, Result};
use clap::{Args, Parser, Subcommand};
use rand::SeedableRng;
use rand_chacha::ChaCha20Rng;
use record::{Order, Recorder};
use sensor::{Sensor, SensorArgs};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Path to a clone of github.com/Shenggan/BCCD_Dataset
    #[arg(long, global = true, default_value = "BCCD_Dataset")]
    dataset: PathBuf,
    /// Output directory for sample files and summary.csv
    #[arg(long, global = true, default_value = "out")]
    out: PathBuf,
    /// Seed of the simulation PRNG. The simulation is deterministic given this seed:
    /// see "A note on the PRNG" in the README.
    #[arg(long, global = true, default_value_t = 1)]
    seed: u64,
    /// Samples per output file (SP 800-90B expects 1,000,000)
    #[arg(long, global = true, default_value_t = 1_000_000)]
    samples: usize,
    /// Name prefix for the output files (defaults to the configuration letter)
    #[arg(long, global = true)]
    name: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Clone, Debug)]
struct OpticsArgs {
    /// Simulation grid size (n×n, power of two is fastest)
    #[arg(long, default_value_t = 256)]
    n: usize,
    /// Number of stacked cell layers (stand in for a volumetric sample)
    #[arg(long, default_value_t = 10)]
    layers: usize,
    /// Median RBC diameter on the simulation grid, in pixels
    #[arg(long, default_value_t = 12.0)]
    cell_px: f64,
    /// Aperture radius as a fraction of n (speckle grain ≈ 1/(2·aperture) pixels)
    #[arg(long, default_value_t = 0.125)]
    aperture: f64,
    /// Inner radius of the sampled annulus, in pixels (excludes unscattered light)
    #[arg(long, default_value_t = 6.0)]
    r_min: f64,
    /// Outer radius of the sampled annulus, as a fraction of n
    #[arg(long, default_value_t = 0.25)]
    r_max: f64,
    /// Spacing of the sampling grid, in pixels
    #[arg(long, default_value_t = 8)]
    spacing: usize,
    /// Refractive index difference between RBC and plasma (1.40 − 1.34)
    #[arg(long, default_value_t = 0.06)]
    delta_n: f64,
    /// Wavelength in µm (532 nm, as in Yoon et al.)
    #[arg(long, default_value_t = 0.532)]
    lambda_um: f64,
}

#[derive(Args, Clone, Debug)]
struct Motion {
    /// Brownian step per frame, standard deviation in pixels per axis
    #[arg(long, default_value_t = 0.0)]
    sigma: f64,
    /// Flow drift per frame along x, in pixels
    #[arg(long, default_value_t = 0.0)]
    drift: f64,
}

#[derive(Subcommand)]
enum Cmd {
    /// A: sensor only, lens capped
    A {
        #[command(flatten)]
        sensor: SensorArgs,
        /// Number of independent pixels to sample
        #[arg(long, default_value_t = 256)]
        pixels: usize,
    },
    /// B: one static smear photographed repeatedly
    B {
        #[command(flatten)]
        sensor: SensorArgs,
        /// Index of the BCCD image to use
        #[arg(long, default_value_t = 0)]
        image: usize,
        /// Spacing of the sampling grid, in pixels
        #[arg(long, default_value_t = 16)]
        spacing: usize,
    },
    /// C: one static speckle frame, noiseless detector, raster order
    C {
        #[command(flatten)]
        optics: OpticsArgs,
        /// Mean signal in digital numbers
        #[arg(long, default_value_t = 60.0)]
        mean_dn: f64,
    },
    /// D/E: moving cells, speckle + sensor, pixel major order
    Dynamic {
        #[command(flatten)]
        optics: OpticsArgs,
        #[command(flatten)]
        motion: Motion,
        #[command(flatten)]
        sensor: SensorArgs,
    },
    /// Dynamic speckle over several Brownian step sizes
    Sweep {
        #[command(flatten)]
        optics: OpticsArgs,
        #[command(flatten)]
        sensor: SensorArgs,
        /// Comma separated Brownian step sizes, in pixels per frame
        #[arg(long, value_delimiter = ',', default_value = "0.02,0.05,0.1,0.2,0.5,1,2,4,8")]
        sigmas: Vec<f64>,
        /// Flow drift per frame along x, in pixels
        #[arg(long, default_value_t = 0.0)]
        drift: f64,
    },
    /// F: dataset JPEG images as they are, raster order
    F,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.cmd {
        Cmd::A { sensor, pixels } => run_a(&cli, sensor, *pixels),
        Cmd::B { sensor, image, spacing } => run_b(&cli, sensor, *image, *spacing),
        Cmd::C { optics, mean_dn } => run_c(&cli, optics, *mean_dn),
        Cmd::Dynamic { optics, motion, sensor } => {
            let name = cli.name.clone().unwrap_or_else(|| "dynamic".into());
            run_dynamic(&cli, &name, optics, motion, sensor, cli.seed)
        }
        Cmd::Sweep { optics, sensor, sigmas, drift } => {
            let prefix = cli.name.clone().unwrap_or_else(|| "sweep".into());
            for (i, &sigma) in sigmas.iter().enumerate() {
                let motion = Motion { sigma, drift: *drift };
                let name = format!("{prefix}_s{sigma}");
                run_dynamic(&cli, &name, optics, &motion, sensor, cli.seed + i as u64)?;
            }
            Ok(())
        }
        Cmd::F => run_f(&cli),
    }
}

fn rng(seed: u64) -> ChaCha20Rng {
    ChaCha20Rng::seed_from_u64(seed)
}

fn run_a(cli: &Cli, s: &SensorArgs, k: usize) -> Result<()> {
    let name = cli.name.clone().unwrap_or_else(|| "a".into());
    let sensor = Sensor::new(s.clone());
    let mut rng = rng(cli.seed);
    let frames = cli.samples.div_ceil(k);
    let mut rec = Recorder::new(k);
    let mut dn = vec![0u8; k];
    for _ in 0..frames {
        dn.iter_mut().for_each(|v| *v = sensor.expose(0.0, &mut rng));
        rec.push(&dn, None);
    }
    let param = format!("gain={} dark_e={} read_e={}", s.gain, s.dark_e, s.read_e);
    rec.finish(&cli.out, &name, "A", &param, Order::PixelMajor, cli.samples)
}

fn run_b(cli: &Cli, s: &SensorArgs, image: usize, spacing: usize) -> Result<()> {
    let name = cli.name.clone().unwrap_or_else(|| "b".into());
    let anns = dataset::load(&cli.dataset)?;
    ensure!(image < anns.len(), "image index out of range (0..{})", anns.len());
    let img = image::open(&anns[image].image)?.to_luma8();
    let (w, h) = img.dimensions();
    let pix: Vec<f64> = (0..h)
        .step_by(spacing)
        .flat_map(|y| (0..w).step_by(spacing).map(move |x| (x, y)))
        .map(|(x, y)| img.get_pixel(x, y).0[0] as f64)
        .collect();
    let mean = pix.iter().sum::<f64>() / pix.len() as f64;
    let rel: Vec<f64> = pix.iter().map(|v| v / mean).collect();

    let sensor = Sensor::new(s.clone());
    let mut rng = rng(cli.seed);
    let k = rel.len();
    let mut rec = Recorder::new(k);
    let mut dn = vec![0u8; k];
    for _ in 0..cli.samples.div_ceil(k) {
        for (d, &r) in dn.iter_mut().zip(&rel) {
            *d = sensor.expose(r, &mut rng);
        }
        rec.push(&dn, None);
    }
    let file = anns[image].image.file_name().unwrap().to_string_lossy();
    let param = format!("image={file} spacing={spacing} pixels={k}");
    rec.finish(&cli.out, &name, "B", &param, Order::PixelMajor, cli.samples)
}

/// Shared setup for the speckle configurations.
struct Speckle {
    n: usize,
    layers: Vec<Vec<rbc::Cell>>,
    aperture: Vec<bool>,
    idx: Vec<usize>,
    fft: optics::Fft2,
    phase: Vec<f64>,
    inten: Vec<f64>,
    rad_per_um: f64,
}

impl Speckle {
    fn new(cli: &Cli, o: &OpticsArgs, rng: &mut ChaCha20Rng) -> Result<Self> {
        let anns = dataset::load(&cli.dataset)?;
        let med = dataset::median_rbc_diameter(&anns);
        let n = o.n;
        let layers = rbc::build_layers(&anns, n, o.layers, o.cell_px, med, rng);
        let aperture = optics::circular_aperture(n, o.aperture * n as f64);
        let idx = optics::annulus_grid(n, o.r_min, o.r_max * n as f64, o.spacing);
        ensure!(!idx.is_empty(), "sampling grid is empty");
        let cells: usize = layers.iter().map(Vec::len).sum();
        eprintln!(
            "median RBC diameter in BCCD: {med:.1} px -> {} px; {} layers, {cells} cells; {} sampled pixels; grain ≈ {:.1} px",
            o.cell_px, o.layers, idx.len(), 1.0 / (2.0 * o.aperture)
        );
        Ok(Self {
            n,
            layers,
            aperture,
            idx,
            fft: optics::Fft2::new(n),
            phase: vec![0.0; n * n],
            inten: vec![0.0; n * n],
            rad_per_um: 2.0 * std::f64::consts::PI * o.delta_n / o.lambda_um,
        })
    }

    /// Renders the current cell configuration and returns the sampled intensities.
    fn frame(&mut self) -> Vec<f64> {
        rbc::render_phase(&self.layers, self.n, self.rad_per_um, &mut self.phase);
        self.fft.intensity(&self.phase, &self.aperture, &mut self.inten);
        self.idx.iter().map(|&i| self.inten[i]).collect()
    }
}

fn contrast(v: &[f64]) -> f64 {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64;
    var.sqrt() / m
}

fn run_c(cli: &Cli, o: &OpticsArgs, mean_dn: f64) -> Result<()> {
    let name = cli.name.clone().unwrap_or_else(|| "c".into());
    let mut rng = rng(cli.seed);
    let mut sp = Speckle::new(cli, o, &mut rng)?;
    let i = sp.frame();
    let mean = i.iter().sum::<f64>() / i.len() as f64;
    eprintln!("speckle contrast over sampled pixels: {:.3}", contrast(&i));
    let dn: Vec<u8> = i.iter().map(|v| sensor::ideal(v / mean, mean_dn)).collect();
    let mut rec = Recorder::new(dn.len());
    rec.push(&dn, None);
    let param = format!("n={} layers={} spacing={}", o.n, o.layers, o.spacing);
    rec.finish(&cli.out, &name, "C", &param, Order::FrameMajor, cli.samples)
}

fn run_dynamic(
    cli: &Cli,
    name: &str,
    o: &OpticsArgs,
    m: &Motion,
    s: &SensorArgs,
    seed: u64,
) -> Result<()> {
    let mut rng = rng(seed);
    let mut sp = Speckle::new(cli, o, &mut rng)?;
    let sensor = Sensor::new(s.clone());
    let k = sp.idx.len();
    let frames = cli.samples.div_ceil(k);

    let first = sp.frame();
    let norm = first.iter().sum::<f64>() / k as f64;
    eprintln!("{name}: speckle contrast (frame 0): {:.3}; {frames} frames", contrast(&first));

    let mut rec = Recorder::new(k);
    let mut dn = vec![0u8; k];
    let mut cur = first;
    while rec.frames() < frames {
        let rel: Vec<f64> = cur.iter().map(|v| v / norm).collect();
        for (d, &r) in dn.iter_mut().zip(&rel) {
            *d = sensor.expose(r, &mut rng);
        }
        rec.push(&dn, Some(&rel));
        rbc::step(&mut sp.layers, sp.n, m.sigma, m.drift, &mut rng);
        cur = sp.frame();
    }
    let param = format!("sigma={} drift={}", m.sigma, m.drift);
    rec.finish(&cli.out, name, "dynamic", &param, Order::PixelMajor, cli.samples)
}

fn run_f(cli: &Cli) -> Result<()> {
    let name = cli.name.clone().unwrap_or_else(|| "f".into());
    let anns = dataset::load(&cli.dataset)?;
    let mut rec: Option<Recorder> = None;
    let mut lsb = Vec::new();
    let mut used = 0;
    for a in &anns {
        let img = image::open(&a.image)?.to_luma8();
        let px = img.into_raw();
        let r = rec.get_or_insert_with(|| Recorder::new(px.len()));
        if px.len() != lsb.len() / r.frames().max(1) && r.frames() > 0 {
            continue; // skip images with a different size
        }
        lsb.extend(px.iter().map(|v| v & 1));
        r.push(&px, None);
        used += 1;
        if lsb.len() >= cli.samples {
            break;
        }
    }
    let rec = rec.expect("no images");
    lsb.truncate(cli.samples);
    std::fs::create_dir_all(&cli.out)?;
    std::fs::write(cli.out.join(format!("{name}_lsb1.bin")), &lsb)?;
    eprintln!(
        "{name}_lsb1.bin: naive min entropy {:.4}, lag1 {:.4}",
        record::naive_min_entropy(&lsb),
        record::lag1(&lsb)
    );
    let param = format!("images={used}");
    rec.finish(&cli.out, &name, "F", &param, Order::FrameMajor, cli.samples)
}
