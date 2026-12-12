//! Red blood cells as a thin phase object.
//!
//! Each cell delays the light passing through it by
//!     φ = (2π/λ) · Δn · t(x, y)
//! where Δn is the refractive index difference between cell and plasma and t is the
//! local cell thickness. A volumetric sample is approximated by stacking several
//! independent layers and adding their phases (projection approximation: no
//! diffraction between layers). This is a deliberate simplification of the multiple
//! scattering that happens in whole blood.

use crate::dataset::Annotation;
use rand::seq::SliceRandom;
use rand::Rng;
use rand_distr::{Distribution, Normal};

#[derive(Clone, Debug)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub rx: f64,
    pub ry: f64,
}

/// Biconcave thickness profile in µm, Evans and Fung (1972) parametrization.
/// `rho2` is the squared normalized radius (0 at the center, 1 at the rim).
/// Gives ~0.81 µm at the center and a rim maximum of ~2.6 µm.
pub fn thickness_um(rho2: f64) -> f64 {
    if rho2 >= 1.0 {
        return 0.0;
    }
    const C0: f64 = 0.81;
    const C1: f64 = 7.83;
    const C2: f64 = -4.39;
    (1.0 - rho2).sqrt() * (C0 + C1 * rho2 + C2 * rho2 * rho2)
}

/// Builds `layers` layers of cells covering an n×n periodic screen.
///
/// Each layer is a mosaic of real BCCD images: the cell positions and sizes come
/// from the annotations, rescaled so that the median RBC diameter is `cell_px`.
pub fn build_layers<R: Rng>(
    anns: &[Annotation],
    n: usize,
    layers: usize,
    cell_px: f64,
    median_diameter: f64,
    rng: &mut R,
) -> Vec<Vec<Cell>> {
    let s = cell_px / median_diameter;
    let nf = n as f64;
    let mut order: Vec<usize> = (0..anns.len()).collect();
    let mut next = 0usize;
    let mut out = Vec::with_capacity(layers);

    for _ in 0..layers {
        let (ox, oy) = (rng.gen_range(0.0..nf), rng.gen_range(0.0..nf));
        let mut cells = Vec::new();
        let mut ty = 0.0;
        while ty < nf {
            let mut tx = 0.0;
            let mut row_h: f64 = 0.0;
            while tx < nf {
                if next % order.len() == 0 {
                    order.shuffle(rng);
                }
                let a = &anns[order[next % order.len()]];
                next += 1;
                for c in &a.rbcs {
                    cells.push(Cell {
                        x: (ox + tx + c.cx * s).rem_euclid(nf),
                        y: (oy + ty + c.cy * s).rem_euclid(nf),
                        rx: c.rx * s,
                        ry: c.ry * s,
                    });
                }
                tx += a.width * s;
                row_h = row_h.max(a.height * s);
            }
            ty += row_h;
        }
        out.push(cells);
    }
    out
}

/// Renders the summed phase of all layers into `out` (n×n, row major, periodic).
pub fn render_phase(layers: &[Vec<Cell>], n: usize, rad_per_um: f64, out: &mut [f64]) {
    out.iter_mut().for_each(|v| *v = 0.0);
    let ni = n as i64;
    for cell in layers.iter().flatten() {
        let x0 = (cell.x - cell.rx).floor() as i64;
        let x1 = (cell.x + cell.rx).ceil() as i64;
        let y0 = (cell.y - cell.ry).floor() as i64;
        let y1 = (cell.y + cell.ry).ceil() as i64;
        for py in y0..=y1 {
            let dy = (py as f64 + 0.5 - cell.y) / cell.ry;
            let row = py.rem_euclid(ni) as usize * n;
            for px in x0..=x1 {
                let dx = (px as f64 + 0.5 - cell.x) / cell.rx;
                let rho2 = dx * dx + dy * dy;
                if rho2 < 1.0 {
                    out[row + px.rem_euclid(ni) as usize] += rad_per_um * thickness_um(rho2);
                }
            }
        }
    }
}

/// Moves every cell by a Brownian step (std `sigma` px per axis) plus a drift along x.
pub fn step<R: Rng>(layers: &mut [Vec<Cell>], n: usize, sigma: f64, drift: f64, rng: &mut R) {
    let nf = n as f64;
    let normal = (sigma > 0.0).then(|| Normal::new(0.0, sigma).unwrap());
    for cell in layers.iter_mut().flatten() {
        let (jx, jy) = match &normal {
            Some(d) => (d.sample(rng), d.sample(rng)),
            None => (0.0, 0.0),
        };
        cell.x = (cell.x + drift + jx).rem_euclid(nf);
        cell.y = (cell.y + jy).rem_euclid(nf);
    }
}
