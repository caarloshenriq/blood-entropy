//! Collects frames, writes sample files for the NIST SP 800-90B tool and computes the
//! quick statistics we compare against it.
//!
//! Output files (one byte per sample, as `ea_non_iid` expects):
//!   <name>_raw8.bin  8 bit pixel values            -> ea_non_iid <file> 8
//!   <name>_thr1.bin  1 bit, pixel > frame mean     -> ea_non_iid <file> 1
//!   <name>_vn1.bin   von Neumann over the thr1 stream -> ea_non_iid <file> 1
//!   <name>_sha256_raw8.bin  raw8 conditioned with SHA-256, 32 bytes in -> 32 bytes out
//!                           -> ea_non_iid <file> 8 (shows how conditioning hides a weak source)
//!   <name>_pool_raw8.bin    same, but chained like an entropy pool: each digest also
//!                           covers the previous one, so repeated input never repeats output

use anyhow::Result;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum Order {
    /// Each pixel's whole time series, one pixel after another. Consecutive samples are
    /// consecutive frames of the same pixel, so temporal correlation shows up at lag 1.
    PixelMajor,
    /// Frame after frame, pixels in raster order (what a naive pipeline would do).
    FrameMajor,
}

pub struct Recorder {
    k: usize,
    raw: Vec<u8>,
    thr: Vec<u8>,
    ideal: Vec<f32>,
    frames: usize,
}

impl Recorder {
    pub fn new(k: usize) -> Self {
        Self { k, raw: Vec::new(), thr: Vec::new(), ideal: Vec::new(), frames: 0 }
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// `dn`: the sampled pixel values of one frame. `ideal`: optional noiseless
    /// intensities of the same pixels, used to measure the decorrelation time.
    pub fn push(&mut self, dn: &[u8], ideal: Option<&[f64]>) {
        assert_eq!(dn.len(), self.k);
        let mean = dn.iter().map(|&v| v as f64).sum::<f64>() / self.k as f64;
        self.raw.extend_from_slice(dn);
        self.thr.extend(dn.iter().map(|&v| (v as f64 > mean) as u8));
        if let Some(i) = ideal {
            self.ideal.extend(i.iter().map(|&v| v as f32));
        }
        self.frames += 1;
    }

    fn ordered(&self, data: &[u8], order: Order) -> Vec<u8> {
        match order {
            Order::FrameMajor => data.to_vec(),
            Order::PixelMajor => {
                let mut v = Vec::with_capacity(data.len());
                for p in 0..self.k {
                    for f in 0..self.frames {
                        v.push(data[f * self.k + p]);
                    }
                }
                v
            }
        }
    }

    /// Decorrelation time in frames: first lag where the mean Pearson correlation
    /// between noiseless frames t and t+lag drops below `level`.
    fn decorrelation(&self, level: f64) -> Option<usize> {
        if self.ideal.is_empty() || self.frames < 3 {
            return None;
        }
        let k = self.k;
        let frame = |f: usize| &self.ideal[f * k..(f + 1) * k];
        let max_lag = (self.frames / 2).min(2000);
        for lag in 1..=max_lag {
            let starts = (self.frames - lag).min(200);
            let mut acc = 0.0;
            for t in 0..starts {
                acc += pearson(frame(t), frame(t + lag));
            }
            if acc / (starts as f64) < level {
                return Some(lag);
            }
        }
        None
    }

    pub fn finish(
        self,
        out: &Path,
        name: &str,
        config: &str,
        param: &str,
        order: Order,
        samples: usize,
    ) -> Result<()> {
        fs::create_dir_all(out)?;
        let mut raw = self.ordered(&self.raw, order);
        let mut thr = self.ordered(&self.thr, order);
        raw.truncate(samples);
        thr.truncate(samples);
        let vn = von_neumann(&thr);

        fs::write(out.join(format!("{name}_raw8.bin")), &raw)?;
        fs::write(out.join(format!("{name}_thr1.bin")), &thr)?;
        fs::write(out.join(format!("{name}_vn1.bin")), &vn)?;
        fs::write(out.join(format!("{name}_sha256_raw8.bin")), sha256_condition(&raw))?;
        fs::write(out.join(format!("{name}_pool_raw8.bin")), sha256_pool(&raw))?;

        let tau_e = self.decorrelation((-1.0f64).exp());
        let tau_50 = self.decorrelation(0.5);
        let fmt = |t: Option<usize>| t.map(|v| v.to_string()).unwrap_or_default();
        let row = format!(
            "{name},{config},{param},{},{:.4},{:.4},{:.4},{:.4},{},{},{:.4}\n",
            raw.len(),
            naive_min_entropy(&raw),
            naive_min_entropy(&thr),
            lag1(&raw),
            lag1(&thr),
            fmt(tau_e),
            fmt(tau_50),
            vn.len() as f64 / thr.len().max(1) as f64,
        );
        append_summary(out, &row)?;
        print!("{row}");
        if raw.len() < 1_000_000 {
            eprintln!("warning: {name} has {} samples; SP 800-90B expects 1,000,000", raw.len());
        }
        Ok(())
    }
}

pub const HEADER: &str = "name,config,param,samples,naive_h_raw8,naive_h_thr1,lag1_raw8,lag1_thr1,tau_e_frames,tau50_frames,vn_rate\n";

pub fn append_summary(out: &Path, row: &str) -> Result<()> {
    let path = out.join("summary.csv");
    let new = !path.exists();
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    if new {
        f.write_all(HEADER.as_bytes())?;
    }
    f.write_all(row.as_bytes())?;
    Ok(())
}

/// The estimate from our first draft: most common value, assuming IID samples.
pub fn naive_min_entropy(data: &[u8]) -> f64 {
    let mut counts = [0usize; 256];
    for &v in data {
        counts[v as usize] += 1;
    }
    let max = *counts.iter().max().unwrap_or(&0) as f64;
    if data.is_empty() || max == 0.0 {
        return 0.0;
    }
    -(max / data.len() as f64).log2()
}

/// Hashes the stream in 32-byte blocks, one SHA-256 digest per block, so the output
/// has the same length as the input. It cannot carry more entropy than the input
/// (no conditioning function creates entropy), but it will look perfect to any
/// statistical test, which is exactly the point of running the NIST tool on it.
pub fn sha256_condition(data: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = data.chunks(32).flat_map(|c| Sha256::digest(c).to_vec()).collect();
    out.truncate(data.len());
    out
}

/// Hashes the stream in 32-byte blocks with a running state, like an entropy pool:
/// state = SHA-256(state || block), and each state is emitted. Identical input blocks
/// no longer produce identical output, so even a nearly constant source looks perfect.
pub fn sha256_pool(data: &[u8]) -> Vec<u8> {
    let mut state = [0u8; 32];
    let mut out = Vec::with_capacity(data.len() + 32);
    for c in data.chunks(32) {
        let mut h = Sha256::new();
        h.update(state);
        h.update(c);
        state.copy_from_slice(&h.finalize());
        out.extend_from_slice(&state);
    }
    out.truncate(data.len());
    out
}

/// Classic von Neumann extractor: 01 -> 0, 10 -> 1, 00 and 11 discarded.
pub fn von_neumann(bits: &[u8]) -> Vec<u8> {
    bits.chunks_exact(2)
        .filter(|p| p[0] != p[1])
        .map(|p| p[0])
        .collect()
}

fn pearson<T: Copy + Into<f64>>(a: &[T], b: &[T]) -> f64 {
    let n = a.len() as f64;
    let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y): (f64, f64) = (x.into(), y.into());
        sa += x;
        sb += y;
        saa += x * x;
        sbb += y * y;
        sab += x * y;
    }
    let cov = sab / n - (sa / n) * (sb / n);
    let va = saa / n - (sa / n).powi(2);
    let vb = sbb / n - (sb / n).powi(2);
    if va <= 0.0 || vb <= 0.0 {
        return 0.0;
    }
    cov / (va * vb).sqrt()
}

pub fn lag1(data: &[u8]) -> f64 {
    if data.len() < 2 {
        return 0.0;
    }
    pearson(&data[..data.len() - 1], &data[1..])
}
