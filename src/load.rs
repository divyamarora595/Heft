//! Turn SVG files, PNG files and icon font glyphs into one alpha square each.

use anyhow::{Result, anyhow};
use resvg::{tiny_skia, usvg};

/// Pixels across the icon frame when rendering vectors. 24 px icons render at 24x.
pub const FRAME: usize = 576;
/// Empty margin, so strokes that touch the frame still have an edge.
pub const PAD: usize = 8;
pub const SIZE: usize = FRAME + 2 * PAD;

/// Alpha square, its side, and the side of the icon frame inside it.
pub type Raster = (Vec<u8>, usize, f64);

pub fn svg(data: &[u8]) -> Result<Raster> {
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let s = tree.size();
    let scale = FRAME as f32 / s.width().max(s.height());
    let mut pix = tiny_skia::Pixmap::new(SIZE as u32, SIZE as u32).unwrap();
    let t = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, PAD as f32, PAD as f32);
    resvg::render(&tree, t, &mut pix.as_mut());
    Ok((pix.data().chunks(4).map(|p| p[3]).collect(), SIZE, FRAME as f64))
}

pub fn png(data: &[u8]) -> Result<Raster> {
    let pix = tiny_skia::Pixmap::decode_png(data)?;
    let (w, h) = (pix.width() as usize, pix.height() as usize);
    // dark ink on an opaque light background has no alpha to read, so take darkness instead
    let opaque = pix.data().chunks(4).all(|q| q[3] == 255);
    let src: Vec<f32> = pix.data().chunks(4).map(|p| if opaque { 255 - p[0].min(p[1]).min(p[2]) } else { p[3] } as f32).collect();
    // Small exports keep their edges in antialiasing; bilinear upsampling turns that into sub-pixel edges.
    let k = (FRAME / w.max(h)).max(1);
    let frame = w.max(h) * k;
    let size = frame + 2 * PAD;
    let at = |x: isize, y: isize| if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { src[y as usize * w + x as usize] };
    let mut a = vec![0u8; size * size];
    for y in 0..h * k {
        for x in 0..w * k {
            let (fx, fy) = ((x as f32 + 0.5) / k as f32 - 0.5, (y as f32 + 0.5) / k as f32 - 0.5);
            let (x0, y0) = (fx.floor() as isize, fy.floor() as isize);
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            let v = at(x0, y0) * (1.0 - tx) * (1.0 - ty) + at(x0 + 1, y0) * tx * (1.0 - ty) + at(x0, y0 + 1) * (1.0 - tx) * ty + at(x0 + 1, y0 + 1) * tx * ty;
            a[(y + PAD) * size + x + PAD] = v.round() as u8;
        }
    }
    Ok((a, size, frame as f64))
}

/// Every glyph in an icon font, named by code point.
pub fn font(data: Vec<u8>) -> Result<Vec<(String, Raster)>> {
    use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
    let font = FontVec::try_from_vec(data).map_err(|_| anyhow!("not a font file"))?;
    let scale = PxScale::from(FRAME as f32);
    let ascent = font.as_scaled(scale).ascent();
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    let mut ids: Vec<_> = font.codepoint_ids().collect();
    ids.sort_by_key(|(_, c)| *c);
    for (gid, ch) in ids {
        if ch.is_whitespace() || ch.is_control() || !seen.insert(gid) {
            continue;
        }
        let glyph = gid.with_scale_and_position(scale, point(PAD as f32, PAD as f32 + ascent));
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let b = outline.px_bounds();
        let mut a = vec![0u8; SIZE * SIZE];
        outline.draw(|x, y, c| {
            let (x, y) = (b.min.x as i64 + x as i64, b.min.y as i64 + y as i64);
            if (0..SIZE as i64).contains(&x) && (0..SIZE as i64).contains(&y) {
                a[y as usize * SIZE + x as usize] = (c.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
        out.push((format!("U+{:04X}", ch as u32), (a, SIZE, FRAME as f64)));
    }
    Ok(out)
}

/// A 40 px white-on-transparent PNG of the raster, for the report page.
pub fn thumb(r: &Raster) -> Vec<u8> {
    const T: usize = 40;
    let (a, size, _) = r;
    let mut pix = tiny_skia::Pixmap::new(T as u32, T as u32).unwrap();
    let k = *size as f64 / T as f64;
    for ty in 0..T {
        for tx in 0..T {
            let (x0, x1) = ((tx as f64 * k) as usize, (((tx + 1) as f64 * k) as usize).min(*size));
            let (y0, y1) = ((ty as f64 * k) as usize, (((ty + 1) as f64 * k) as usize).min(*size));
            let mut sum = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    sum += a[y * size + x] as u32;
                }
            }
            let v = (sum / ((x1 - x0) * (y1 - y0)).max(1) as u32) as u8;
            pix.pixels_mut()[ty * T + tx] = tiny_skia::PremultipliedColorU8::from_rgba(v, v, v, v).unwrap();
        }
    }
    pix.encode_png().unwrap_or_default()
}
