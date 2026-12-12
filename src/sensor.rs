//! A simple camera model: photon shot noise and dark current (Poisson), read noise
//! (Gaussian), gain and 8 bit quantization.

use clap::Args;
use rand::Rng;
use rand_distr::{Distribution, Normal, Poisson};

#[derive(Args, Clone, Debug)]
pub struct SensorArgs {
    /// Mean signal, in digital numbers, for a pixel at the mean intensity
    #[arg(long, default_value_t = 60.0)]
    pub mean_dn: f64,
    /// Dark current electrons per exposure
    #[arg(long, default_value_t = 5.0)]
    pub dark_e: f64,
    /// Read noise standard deviation, in electrons
    #[arg(long, default_value_t = 3.0)]
    pub read_e: f64,
    /// Conversion gain, electrons per digital number
    #[arg(long, default_value_t = 20.0)]
    pub gain: f64,
    /// Black level offset, in digital numbers
    #[arg(long, default_value_t = 10.0)]
    pub offset_dn: f64,
}

pub struct Sensor {
    cfg: SensorArgs,
    read: Option<Normal<f64>>,
}

impl Sensor {
    pub fn new(cfg: SensorArgs) -> Self {
        let read = (cfg.read_e > 0.0).then(|| Normal::new(0.0, cfg.read_e).unwrap());
        Self { cfg, read }
    }

    /// One exposure of a pixel whose intensity is `rel` times the mean intensity.
    pub fn expose<R: Rng>(&self, rel: f64, rng: &mut R) -> u8 {
        let lambda = rel.max(0.0) * self.cfg.mean_dn * self.cfg.gain + self.cfg.dark_e;
        let mut e = if lambda > 0.0 {
            Poisson::new(lambda).unwrap().sample(rng)
        } else {
            0.0
        };
        if let Some(r) = &self.read {
            e += r.sample(rng);
        }
        (e / self.cfg.gain + self.cfg.offset_dn).round().clamp(0.0, 255.0) as u8
    }
}

/// Noiseless 8 bit quantization, for the "geometry only" configuration.
pub fn ideal(rel: f64, mean_dn: f64) -> u8 {
    (rel * mean_dn).round().clamp(0.0, 255.0) as u8
}
