//! Far field (Fraunhofer) propagation: I(u, v) = |FFT2(A · e^{iφ})|².
//!
//! The aperture A is fixed in space while the cells move behind it. That matters:
//! translating the whole field would only add a linear phase in the Fourier plane and
//! leave the intensity unchanged (shift theorem). The speckle decorrelates because
//! different cells enter and leave the aperture.

use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::sync::Arc;

pub struct Fft2 {
    n: usize,
    fft: Arc<dyn Fft<f64>>,
    buf: Vec<Complex<f64>>,
    col: Vec<Complex<f64>>,
}

impl Fft2 {
    pub fn new(n: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(n);
        Self {
            n,
            fft,
            buf: vec![Complex::new(0.0, 0.0); n * n],
            col: vec![Complex::new(0.0, 0.0); n],
        }
    }

    /// Writes the far field intensity of the field `aperture · e^{i·phase}` into `out`.
    pub fn intensity(&mut self, phase: &[f64], aperture: &[bool], out: &mut [f64]) {
        let n = self.n;
        for ((b, &p), &a) in self.buf.iter_mut().zip(phase).zip(aperture) {
            *b = if a { Complex::from_polar(1.0, p) } else { Complex::new(0.0, 0.0) };
        }
        for row in self.buf.chunks_mut(n) {
            self.fft.process(row);
        }
        for c in 0..n {
            for r in 0..n {
                self.col[r] = self.buf[r * n + c];
            }
            self.fft.process(&mut self.col);
            for r in 0..n {
                self.buf[r * n + c] = self.col[r];
            }
        }
        for (o, b) in out.iter_mut().zip(&self.buf) {
            *o = b.norm_sqr();
        }
    }
}

/// Centered circular aperture of radius `radius` pixels.
pub fn circular_aperture(n: usize, radius: f64) -> Vec<bool> {
    let c = n as f64 / 2.0;
    (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) as f64 + 0.5 - c, (i / n) as f64 + 0.5 - c);
            x * x + y * y <= radius * radius
        })
        .collect()
}

/// Indices of Fourier plane pixels on a square grid with the given spacing, inside an
/// annulus around DC. DC sits at index 0 (unshifted FFT), so coordinates wrap.
/// Excluding the center removes the unscattered light; the outer radius keeps us
/// inside the bright part of the speckle envelope.
pub fn annulus_grid(n: usize, r_min: f64, r_max: f64, spacing: usize) -> Vec<usize> {
    let r = r_max.ceil() as i64;
    let s = spacing.max(1) as i64;
    let ni = n as i64;
    let mut idx = Vec::new();
    let mut v = -(r / s) * s;
    while v <= r {
        let mut u = -(r / s) * s;
        while u <= r {
            let d = ((u * u + v * v) as f64).sqrt();
            if d >= r_min && d <= r_max {
                idx.push(v.rem_euclid(ni) as usize * n + u.rem_euclid(ni) as usize);
            }
            u += s;
        }
        v += s;
    }
    idx.sort_unstable();
    idx.dedup();
    idx
}
