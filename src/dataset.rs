//! Minimal reader for the BCCD dataset (github.com/Shenggan/BCCD_Dataset, MIT license).
//!
//! We only need the red blood cell bounding boxes from the Pascal VOC annotations,
//! so instead of pulling an XML crate we scan for the handful of tags we use.

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// A red blood cell as an axis aligned ellipse, in the original image's pixel coordinates.
#[derive(Clone, Debug)]
pub struct BoxCell {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
}

#[derive(Clone, Debug)]
pub struct Annotation {
    pub image: PathBuf,
    pub width: f64,
    pub height: f64,
    pub rbcs: Vec<BoxCell>,
}

fn tag<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = s.find(&open)? + open.len();
    let end = start + s[start..].find(&close)?;
    Some(s[start..end].trim())
}

fn num(s: &str, name: &str) -> Option<f64> {
    tag(s, name)?.parse().ok()
}

/// Loads every annotation that has at least one RBC, sorted by file name for determinism.
pub fn load(root: &Path) -> Result<Vec<Annotation>> {
    let ann_dir = root.join("BCCD/Annotations");
    let img_dir = root.join("BCCD/JPEGImages");
    let mut paths: Vec<_> = fs::read_dir(&ann_dir)
        .with_context(|| format!("reading {}", ann_dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "xml"))
        .collect();
    paths.sort();

    let mut out = Vec::new();
    for p in paths {
        let xml = fs::read_to_string(&p)?;
        let Some(file) = tag(&xml, "filename") else { continue };
        let image = img_dir.join(file);
        if !image.exists() {
            continue;
        }
        let size = tag(&xml, "size").unwrap_or("");
        let (Some(width), Some(height)) = (num(size, "width"), num(size, "height")) else {
            continue;
        };

        let mut rbcs = Vec::new();
        for obj in xml.split("<object>").skip(1) {
            if tag(obj, "name") != Some("RBC") {
                continue;
            }
            let bb = tag(obj, "bndbox").unwrap_or("");
            if let (Some(x0), Some(y0), Some(x1), Some(y1)) =
                (num(bb, "xmin"), num(bb, "ymin"), num(bb, "xmax"), num(bb, "ymax"))
            {
                if x1 > x0 && y1 > y0 {
                    rbcs.push(BoxCell {
                        cx: (x0 + x1) / 2.0,
                        cy: (y0 + y1) / 2.0,
                        rx: (x1 - x0) / 2.0,
                        ry: (y1 - y0) / 2.0,
                    });
                }
            }
        }
        if !rbcs.is_empty() {
            out.push(Annotation { image, width, height, rbcs });
        }
    }
    anyhow::ensure!(!out.is_empty(), "no annotations found under {}", root.display());
    Ok(out)
}

/// Median RBC diameter (in original image pixels) across the whole dataset.
pub fn median_rbc_diameter(anns: &[Annotation]) -> f64 {
    let mut d: Vec<f64> = anns
        .iter()
        .flat_map(|a| a.rbcs.iter().map(|c| c.rx + c.ry))
        .collect();
    d.sort_by(|a, b| a.total_cmp(b));
    d[d.len() / 2]
}
