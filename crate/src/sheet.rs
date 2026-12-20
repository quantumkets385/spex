// SPDX-License-Identifier: MIT
// Horizontal and grid sprite-sheet assembler with optional JSON atlas output.

use crate::audit::push_json_escaped;
use crate::img::{push_u64, RgbaImage};

#[derive(Clone, Debug)]
pub struct SheetOptions {
    pub cols: usize, // 0 => single horizontal strip (all frames in 1 row)
    pub pad: usize,
    pub scale: usize,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self {
            cols: 0,
            pad: 0,
            scale: 1,
        }
    }
}

pub struct SheetResult {
    pub image: RgbaImage,
    pub frame_w: usize,
    pub frame_h: usize,
    pub cols: usize,
    pub rows: usize,
    pub rects: Vec<(usize, usize, usize, usize)>, // (x, y, w, h) per frame
}

pub fn assemble_sheet(frames: &[RgbaImage], opts: &SheetOptions) -> Result<SheetResult, String> {
    if frames.is_empty() {
        return Err(String::from("sheet requires at least one input PNG"));
    }
    if opts.scale == 0 {
        return Err(String::from("scale must be >= 1"));
    }

    let mut max_w = 0usize;
    let mut max_h = 0usize;
    for f in frames {
        if f.width > max_w {
            max_w = f.width;
        }
        if f.height > max_h {
            max_h = f.height;
        }
    }
    if max_w == 0 || max_h == 0 {
        return Err(String::from("empty frame dimensions"));
    }

    let n = frames.len();
    let cols = if opts.cols == 0 || opts.cols > n {
        n
    } else {
        opts.cols
    };
    let rows = (n + cols - 1) / cols;

    let cell_w = max_w + opts.pad * 2;
    let cell_h = max_h + opts.pad * 2;
    let sheet_w = cols
        .checked_mul(cell_w)
        .ok_or_else(|| String::from("sheet width overflow"))?;
    let sheet_h = rows
        .checked_mul(cell_h)
        .ok_or_else(|| String::from("sheet height overflow"))?;

    let mut canvas = RgbaImage::new(sheet_w, sheet_h);
    let mut rects = Vec::with_capacity(n);

    for (idx, f) in frames.iter().enumerate() {
        let c = idx % cols;
        let r = idx / cols;
        // Center horizontally and align bottom vertically inside cell.
        let ox = c * cell_w + opts.pad + (max_w - f.width) / 2;
        let oy = r * cell_h + opts.pad + (max_h - f.height);
        for y in 0..f.height {
            for x in 0..f.width {
                canvas.set(ox + x, oy + y, f.get(x, y));
            }
        }
        rects.push((
            c * cell_w * opts.scale,
            r * cell_h * opts.scale,
            cell_w * opts.scale,
            cell_h * opts.scale,
        ));
    }

    let final_img = canvas.scale_nearest(opts.scale)?;
    Ok(SheetResult {
        image: final_img,
        frame_w: cell_w * opts.scale,
        frame_h: cell_h * opts.scale,
        cols,
        rows,
        rects,
    })
}

pub fn format_sheet_meta_json(
    sheet_file: &str,
    frame_names: &[String],
    res: &SheetResult,
) -> String {
    let mut s = String::with_capacity(256 + frame_names.len() * 64);
    s.push_str("{\"image\":\"");
    push_json_escaped(&mut s, sheet_file);
    s.push_str("\",\"width\":");
    push_u64(&mut s, res.image.width as u64);
    s.push_str(",\"height\":");
    push_u64(&mut s, res.image.height as u64);
    s.push_str(",\"frameWidth\":");
    push_u64(&mut s, res.frame_w as u64);
    s.push_str(",\"frameHeight\":");
    push_u64(&mut s, res.frame_h as u64);
    s.push_str(",\"cols\":");
    push_u64(&mut s, res.cols as u64);
    s.push_str(",\"rows\":");
    push_u64(&mut s, res.rows as u64);
    s.push_str(",\"frames\":[");
    for (i, &(x, y, w, h)) in res.rects.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str("{\"index\":");
        push_u64(&mut s, i as u64);
        if i < frame_names.len() {
            s.push_str(",\"name\":\"");
            push_json_escaped(&mut s, &frame_names[i]);
            s.push('"');
        }
        s.push_str(",\"x\":");
        push_u64(&mut s, x as u64);
        s.push_str(",\"y\":");
        push_u64(&mut s, y as u64);
        s.push_str(",\"w\":");
        push_u64(&mut s, w as u64);
        s.push_str(",\"h\":");
        push_u64(&mut s, h as u64);
        s.push('}');
    }
    s.push_str("]}\n");
    s
}
