//! Finds the game's missing-texture checkerboard (magenta and black squares) in a screenshot.
use std::{fs::File, path::Path};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Report {
    pub magenta: usize,
    /// Crossings of the magenta/black checker (a 4x4 pixel block of four squares alternating the two colours).
    pub checker_edges: usize,
    pub flagged: bool,
}

const MIN_MAGENTA: usize = 100;
const MIN_EDGES: usize = 4;

/// The missing texture's #F800F8, darkened by light: its green stays near 0, purple art's does not.
fn magenta(p: &[u8]) -> bool {
    p[0] >= 120 && p[2] >= 120 && p[1] <= p[0] / 5 && p[0].abs_diff(p[2]) <= 40
}

fn black(p: &[u8]) -> bool {
    p[0] <= 30 && p[1] <= 30 && p[2] <= 30
}

/// `rgb` is `width * height` pixels of 3 bytes; `region` limits the search.
pub fn analyze(width: u32, height: u32, rgb: &[u8], region: Option<Rect>) -> Report {
    let r = region.unwrap_or(Rect { x: 0, y: 0, w: width, h: height });
    let (x1, y1) = ((r.x + r.w).min(width), (r.y + r.h).min(height));
    let px = |x: u32, y: u32| {
        let i = (y as usize * width as usize + x as usize) * 3;
        &rgb[i..i + 3]
    };
    let mut rep = Report::default();
    for y in r.y..y1 {
        for x in r.x..x1 {
            if magenta(px(x, y)) {
                rep.magenta += 1;
            }
            // A crossing of the checker: four 2x2 squares, one colour along a diagonal and the other
            // across it. Purple art beside black has edges but no such crossing, and particles a
            // pixel wide that touch at a corner have no squares.
            if x + 3 < x1 && y + 3 < y1 {
                let checker = |along: fn(&[u8]) -> bool, across: fn(&[u8]) -> bool| {
                    (0..16).all(|i| {
                        let (dx, dy) = (i % 4, i / 4);
                        let is = if (dx < 2) == (dy < 2) { along } else { across };
                        is(px(x + dx, y + dy))
                    })
                };
                rep.checker_edges += usize::from(checker(magenta, black) || checker(black, magenta));
            }
        }
    }
    rep.flagged = rep.magenta >= MIN_MAGENTA && rep.checker_edges >= MIN_EDGES;
    rep
}

pub fn analyze_png(path: &Path, region: Option<Rect>) -> Result<Report, String> {
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let mut dec = png::Decoder::new(std::io::BufReader::new(File::open(path).map_err(|e| err(&e))?));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| err(&e))?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(|| err(&"image too large"))?];
    let info = reader.next_frame(&mut buf).map_err(|e| err(&e))?;
    let n = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => return Ok(Report::default()),
        other => return Err(err(&format!("colour type {other:?}"))),
    };
    let rgb: Vec<u8> = buf[..info.buffer_size()].chunks(n).flat_map(|p| [p[0], p[1], p[2]]).collect();
    Ok(analyze(info.width, info.height, &rgb, region))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                v.extend(f(x, y));
            }
        }
        v
    }
    const M: [u8; 3] = [255, 0, 255];
    const K: [u8; 3] = [0, 0, 0];

    #[test]
    fn checkerboard_is_flagged() {
        let img = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { M } else { K });
        let r = analyze(64, 64, &img, None);
        assert!(r.flagged, "{r:?}");
        // shaded (darker) squares still count
        let img = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { [200, 0, 200] } else { [5, 0, 5] });
        assert!(analyze(64, 64, &img, None).flagged);
    }

    #[test]
    fn solid_magenta_grey_and_dark_red_are_not() {
        assert!(!analyze(64, 64, &image(64, 64, |_, _| M), None).flagged);
        assert!(!analyze(64, 64, &image(64, 64, |_, _| [128, 128, 128]), None).flagged);
        let red = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { [150, 20, 20] } else { K });
        assert!(!analyze(64, 64, &red, None).flagged);
    }

    #[test]
    fn purple_art_beside_black_is_not_a_missing_texture() {
        let img = image(64, 64, |x, _| if x % 16 < 8 { [160, 0, 190] } else { K });
        let r = analyze(64, 64, &img, None);
        assert!(r.magenta >= MIN_MAGENTA && !r.flagged, "{r:?}");
        // Single-pixel purple particles on a black sky do cross like the checker.
        let particles = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { [132, 39, 151] } else { K });
        assert!(!analyze(64, 64, &particles, None).flagged);
        let dim = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { [124, 0, 124] } else { K });
        assert!(analyze(64, 64, &dim, None).flagged);
    }

    #[test]
    fn small_purple_particles_on_black_are_not_a_missing_texture() {
        // A dragon's trail in a dark sky: the checker's own hue, a pixel wide, touching at corners.
        let trail = image(64, 64, |x, y| if x % 8 == y % 8 && x % 8 < 5 { [147, 7, 146] } else { K });
        let r = analyze(64, 64, &trail, None);
        assert!(r.magenta >= MIN_MAGENTA && !r.flagged, "{r:?}");
        // An item's 16 pixels still show their one crossing each.
        let items = image(64, 64, |x, y| if x % 32 < 16 && (x % 16 / 8 + y / 8) % 2 == 0 { [147, 7, 146] } else { K });
        assert!(analyze(64, 64, &items, None).flagged);
    }

    #[test]
    fn region_limits_the_search() {
        let img = image(128, 64, |x, y| if x < 64 && (x / 8 + y / 8) % 2 == 0 { M } else { K });
        assert!(analyze(128, 64, &img, Some(Rect { x: 0, y: 0, w: 64, h: 64 })).flagged);
        assert!(!analyze(128, 64, &img, Some(Rect { x: 64, y: 0, w: 64, h: 64 })).flagged);
    }

    #[test]
    fn reads_a_png_file() {
        let t = crate::convert::Scratch::new("tex").unwrap();
        let p = t.0.join("a.png");
        let img = image(64, 64, |x, y| if (x / 8 + y / 8) % 2 == 0 { M } else { K });
        let mut enc = png::Encoder::new(File::create(&p).unwrap(), 64, 64);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&img).unwrap();
        assert!(analyze_png(&p, None).unwrap().flagged);
        assert!(analyze_png(&t.0.join("none.png"), None).is_err());
    }
}
