//! Stroke and ink weight of one rasterized icon.
//!
//! The stroke width is read the way a person sees it: from pixels, not markup.
//! A distance transform gives, for every ink pixel, how far the nearest empty pixel
//! is. Along the centre line (the skeleton) that distance is half the stroke. Joins
//! and ends would skew it, so pixels near them are skipped and the median is taken.

/// Squared Euclidean distance from each pixel to the nearest background pixel
/// (Felzenszwalb and Huttenlocher, exact, linear time).
pub fn edt(mask: &[bool], w: usize, h: usize) -> Vec<f64> {
    const INF: f64 = 1e20;
    let mut g: Vec<f64> = mask.iter().map(|&m| if m { INF } else { 0.0 }).collect();
    let mut f = vec![0.0; w.max(h)];
    let mut out = vec![0.0; w.max(h)];
    for x in 0..w {
        for y in 0..h {
            f[y] = g[y * w + x];
        }
        dt1(&f[..h], &mut out[..h]);
        for y in 0..h {
            g[y * w + x] = out[y];
        }
    }
    for y in 0..h {
        f[..w].copy_from_slice(&g[y * w..y * w + w]);
        dt1(&f[..w], &mut out[..w]);
        g[y * w..y * w + w].copy_from_slice(&out[..w]);
    }
    g
}

fn dt1(f: &[f64], d: &mut [f64]) {
    let n = f.len();
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    let cross = |q: usize, p: usize| ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
    for q in 1..n {
        let mut s = cross(q, v[k]);
        while s <= z[k] {
            k -= 1;
            s = cross(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        d[q] = (q as f64 - v[k] as f64).powi(2) + f[v[k]];
    }
}

/// One pixel wide centre lines (Zhang and Suen thinning).
pub fn skeleton(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut s = mask.to_vec();
    let mut del = vec![];
    loop {
        let mut changed = false;
        for step in 0..2 {
            del.clear();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    if !s[y * w + x] {
                        continue;
                    }
                    let p = |dx: isize, dy: isize| s[(y as isize + dy) as usize * w + (x as isize + dx) as usize] as u8;
                    // P2..P9 clockwise from north
                    let n = [p(0, -1), p(1, -1), p(1, 0), p(1, 1), p(0, 1), p(-1, 1), p(-1, 0), p(-1, -1)];
                    let b: u8 = n.iter().sum();
                    let a = (0..8).filter(|&i| n[i] == 0 && n[(i + 1) % 8] == 1).count();
                    let (c1, c2) = if step == 0 {
                        (n[0] * n[2] * n[4], n[2] * n[4] * n[6])
                    } else {
                        (n[0] * n[2] * n[6], n[0] * n[4] * n[6])
                    };
                    if (2..=6).contains(&b) && a == 1 && c1 == 0 && c2 == 0 {
                        del.push(y * w + x);
                    }
                }
            }
            for &i in &del {
                s[i] = false;
            }
            changed |= !del.is_empty();
        }
        if !changed {
            return s;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Weight {
    /// Stroke width in pixels at a 24 px icon size.
    pub stroke: f64,
    /// Share of the icon square covered by ink, 0 to 1.
    pub ink: f64,
    /// Centre-line pixels the stroke was measured on.
    pub samples: usize,
}

/// `alpha` is a square of `size` pixels whose icon frame spans `frame` pixels.
pub fn measure(alpha: &[u8], size: usize, frame: f64) -> Option<Weight> {
    let mask: Vec<bool> = alpha.iter().map(|&a| a >= 128).collect();
    if !mask.iter().any(|&m| m) {
        return None;
    }
    let ink = alpha.iter().map(|&a| a as f64 / 255.0).sum::<f64>() / (frame * frame);
    let dist = edt(&mask, size, size);
    let skel = skeleton(&mask, size, size);
    let idx = |x: usize, y: usize| y * size + x;
    let neighbours = |x: usize, y: usize| {
        let mut n = 0;
        for dy in -1isize..=1 {
            for dx in -1isize..=1 {
                if (dx, dy) != (0, 0) && skel[idx((x as isize + dx) as usize, (y as isize + dy) as usize)] {
                    n += 1;
                }
            }
        }
        n
    };
    let mut special = vec![];
    let mut line = vec![];
    for y in 1..size - 1 {
        for x in 1..size - 1 {
            if skel[idx(x, y)] {
                if neighbours(x, y) == 2 { line.push((x, y)) } else { special.push((x, y)) }
            }
        }
    }
    let mut d: Vec<f64> = line
        .iter()
        .filter(|&&(x, y)| {
            let r = 2.0 * dist[idx(x, y)].sqrt();
            special.iter().all(|&(sx, sy)| ((sx as f64 - x as f64).powi(2) + (sy as f64 - y as f64).powi(2)).sqrt() > r)
        })
        .map(|&(x, y)| dist[idx(x, y)].sqrt())
        .collect();
    if d.len() < 8 {
        // shortcut: tiny or blob-like shapes have no clean centre line, so every skeleton pixel counts
        d = line.iter().chain(&special).map(|&(x, y)| dist[idx(x, y)].sqrt()).collect();
    }
    if d.is_empty() {
        // a filled dot thins away to nothing; its thickness is its widest point
        d.push(dist.iter().cloned().fold(0.0, f64::max).sqrt());
        let half = d[0];
        return Some(Weight { stroke: (2.0 * half - 0.5) * 24.0 / frame, ink, samples: 0 });
    }
    let half = median(&mut d)?;
    // A band n pixels wide has its centre n/2 to (n+1)/2 from the nearest empty pixel centre.
    let width = 2.0 * half - 0.5;
    Some(Weight { stroke: width * 24.0 / frame, ink, samples: d.len() })
}

pub fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let m = v.len() / 2;
    Some(if v.len() % 2 == 1 { v[m] } else { (v[m - 1] + v[m]) / 2.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load;

    fn icon(stroke: f64, body: &str) -> Weight {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        );
        let (alpha, size, frame) = load::svg(svg.as_bytes()).unwrap();
        measure(&alpha, size, frame).unwrap()
    }

    #[test]
    fn straight_line_widths() {
        for s in [1.0, 1.5, 2.0, 2.5, 3.0] {
            let m = icon(s, r#"<path d="M4 12h16"/>"#).stroke;
            assert!((m - s).abs() < 0.1, "stroke {s} measured {m}");
        }
    }

    #[test]
    fn shapes_with_joins_and_curves() {
        let shapes = [
            r#"<circle cx="12" cy="12" r="9"/>"#,
            r#"<path d="M5 12l5 5L20 7"/>"#,
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M9 21V9"/>"#,
            r#"<path d="M12 2v20M2 12h20"/>"#,
        ];
        for body in shapes {
            for s in [1.5, 2.0] {
                let m = icon(s, body).stroke;
                assert!((m - s).abs() < 0.12, "{body} at {s} measured {m}");
            }
        }
    }

    #[test]
    fn edt_matches_brute_force() {
        let (w, h) = (9, 7);
        let mask: Vec<bool> = (0..w * h).map(|i| (i * 7 + i / 3) % 5 != 0).collect();
        let fast = edt(&mask, w, h);
        for y in 0..h {
            for x in 0..w {
                let mut best = f64::MAX;
                for by in 0..h {
                    for bx in 0..w {
                        if !mask[by * w + bx] {
                            best = best.min(((bx as f64 - x as f64).powi(2)) + (by as f64 - y as f64).powi(2));
                        }
                    }
                }
                let want = if mask[y * w + x] { best } else { 0.0 };
                assert_eq!(fast[y * w + x], want, "at {x},{y}");
            }
        }
    }
}
