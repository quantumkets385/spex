// SPDX-License-Identifier: MIT
// AI fake-pixel cleaner ("snap" / "clean"):
// - Optional border flood-fill chroma-key background removal (--bg auto | #RRGGBB)
// - Auto or fixed virtual-grid pitch detection + phase alignment
// - Center-zone mode/median voting to eliminate mixels and anti-aliased fringe
// - Hard alpha thresholding (guarantees semiAlphaPx == 0)
// - Optional tight trim + padding, palette quantization, and integer NEAREST upscale

use crate::audit::detect_pitch;
use crate::img::{pack_rgba, rgb_dist_l1, unpack_rgba, RgbaImage};

#[derive(Clone, Debug)]
pub enum BgMode {
    None,
    Auto,
    Color([u8; 3]),
}

#[derive(Clone, Debug)]
pub struct SnapOptions {
    pub pitch: Option<usize>,
    pub scale: usize,
    pub alpha_thresh: u8,
    pub bg: BgMode,
    pub bg_tol: u32,
    pub trim: bool,
    pub pad: usize,
    pub max_colors: Option<usize>,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self {
            pitch: None,
            scale: 1,
            alpha_thresh: 128,
            bg: BgMode::None,
            bg_tol: 48,
            trim: false,
            pad: 0,
            max_colors: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SnapResult {
    pub image: RgbaImage,
    pub detected_pitch: usize,
    pub native_width: usize,
    pub native_height: usize,
}

pub fn snap_clean(input: &RgbaImage, opts: &SnapOptions) -> Result<SnapResult, String> {
    if opts.scale == 0 {
        return Err(String::from("scale must be >= 1"));
    }

    let mut work = input.clone();

    // Step 1: Optional border flood-fill chroma-key removal.
    match opts.bg {
        BgMode::None => {}
        BgMode::Auto => {
            let bg = detect_border_median_rgb(&work);
            flood_key_background(&mut work, bg, opts.bg_tol);
        }
        BgMode::Color(bg) => {
            flood_key_background(&mut work, bg, opts.bg_tol);
        }
    }

    // Step 2: Determine virtual pixel pitch and phase.
    let (pitch, phase_x, phase_y) = match opts.pitch {
        Some(p) if p >= 1 => (p, 0usize, 0usize),
        _ => {
            let est = detect_pitch(&work, 32);
            (est.pitch, est.phase_x, est.phase_y)
        }
    };

    // Step 3: Center-zone majority/mode voting per virtual cell + hard alpha thresholding.
    let cols = if work.width > phase_x {
        (work.width - phase_x) / pitch
    } else {
        1
    };
    let rows = if work.height > phase_y {
        (work.height - phase_y) / pitch
    } else {
        1
    };

    let mut native = RgbaImage::new(cols, rows);
    if pitch == 1 {
        for y in 0..rows {
            for x in 0..cols {
                let mut px = work.get(phase_x + x, phase_y + y);
                if px[3] < opts.alpha_thresh {
                    px = [0, 0, 0, 0];
                } else {
                    px[3] = 255;
                }
                native.set(x, y, px);
            }
        }
    } else {
        // Sample inner core (skip 1px outer ring when pitch >= 4 to dodge anti-aliased boundaries).
        let margin = if pitch >= 4 { 1usize } else { 0usize };
        let mut samples = Vec::with_capacity(pitch * pitch);
        for cy in 0..rows {
            let y0 = phase_y + cy * pitch;
            for cx in 0..cols {
                let x0 = phase_x + cx * pitch;
                samples.clear();
                let mut visible_count = 0usize;
                let mut total_count = 0usize;

                for dy in margin..(pitch - margin) {
                    for dx in margin..(pitch - margin) {
                        let px = work.get(x0 + dx, y0 + dy);
                        total_count += 1;
                        if px[3] >= opts.alpha_thresh {
                            visible_count += 1;
                            samples.push(pack_rgba([px[0], px[1], px[2], 255]));
                        }
                    }
                }

                if total_count == 0 || visible_count * 2 < total_count {
                    native.set(cx, cy, [0, 0, 0, 0]);
                } else {
                    let chosen = mode_or_medoid(&samples);
                    native.set(cx, cy, unpack_rgba(chosen));
                }
            }
        }
    }

    // Step 4: Optional palette quantization (pure-integer 5-5-5 popularity + nearest snap).
    if let Some(max_c) = opts.max_colors {
        if max_c > 0 && max_c <= 255 {
            quantize_image_inplace(&mut native, max_c);
        }
    }

    // Step 5: Optional tight trim + padding.
    if opts.trim {
        native = native.trim_transparent(opts.pad);
    } else if opts.pad > 0 {
        let nw = native.width + opts.pad * 2;
        let nh = native.height + opts.pad * 2;
        let mut padded = RgbaImage::new(nw, nh);
        for y in 0..native.height {
            for x in 0..native.width {
                padded.set(x + opts.pad, y + opts.pad, native.get(x, y));
            }
        }
        native = padded;
    }

    let native_w = native.width;
    let native_h = native.height;

    // Step 6: Integer NEAREST upscale.
    let final_img = native.scale_nearest(opts.scale)?;

    Ok(SnapResult {
        image: final_img,
        detected_pitch: pitch,
        native_width: native_w,
        native_height: native_h,
    })
}

fn detect_border_median_rgb(img: &RgbaImage) -> [u8; 3] {
    let mut hr = [0u32; 256];
    let mut hg = [0u32; 256];
    let mut hb = [0u32; 256];
    let mut count = 0u32;

    let w = img.width;
    let h = img.height;
    let strip = 4usize.min(w).min(h);

    for y in 0..h {
        let is_tb = y < strip || y + strip >= h;
        for x in 0..w {
            if !is_tb && x >= strip && x + strip < w {
                continue;
            }
            let px = img.get(x, y);
            if px[3] > 0 {
                hr[px[0] as usize] += 1;
                hg[px[1] as usize] += 1;
                hb[px[2] as usize] += 1;
                count += 1;
            }
        }
    }

    if count == 0 {
        return [0, 0, 0];
    }
    [
        hist_median(&hr, count),
        hist_median(&hg, count),
        hist_median(&hb, count),
    ]
}

fn hist_median(hist: &[u32; 256], total: u32) -> u8 {
    let half = total / 2;
    let mut acc = 0u32;
    for i in 0..256 {
        acc += hist[i];
        if acc >= half {
            return i as u8;
        }
    }
    0
}

fn flood_key_background(img: &mut RgbaImage, bg: [u8; 3], tol: u32) {
    let w = img.width;
    let h = img.height;
    let max_l1 = tol.saturating_mul(3);
    let mut visited = vec![0u8; w * h];
    let mut queue: Vec<usize> = Vec::with_capacity((w + h) * 4);

    // Seed all border pixels that match background within tolerance.
    for x in 0..w {
        try_seed(img, x, 0, bg, max_l1, &mut visited, &mut queue);
        if h > 1 {
            try_seed(img, x, h - 1, bg, max_l1, &mut visited, &mut queue);
        }
    }
    for y in 1..h.saturating_sub(1) {
        try_seed(img, 0, y, bg, max_l1, &mut visited, &mut queue);
        if w > 1 {
            try_seed(img, w - 1, y, bg, max_l1, &mut visited, &mut queue);
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let idx = queue[head];
        head += 1;
        let x = idx % w;
        let y = idx / w;
        img.set(x, y, [0, 0, 0, 0]);

        if x > 0 {
            try_seed(img, x - 1, y, bg, max_l1, &mut visited, &mut queue);
        }
        if x + 1 < w {
            try_seed(img, x + 1, y, bg, max_l1, &mut visited, &mut queue);
        }
        if y > 0 {
            try_seed(img, x, y - 1, bg, max_l1, &mut visited, &mut queue);
        }
        if y + 1 < h {
            try_seed(img, x, y + 1, bg, max_l1, &mut visited, &mut queue);
        }
    }
}

#[inline]
fn try_seed(
    img: &RgbaImage,
    x: usize,
    y: usize,
    bg: [u8; 3],
    max_l1: u32,
    visited: &mut [u8],
    queue: &mut Vec<usize>,
) {
    let idx = y * img.width + x;
    if visited[idx] != 0 {
        return;
    }
    let px = img.get(x, y);
    if px[3] == 0 || rgb_dist_l1([px[0], px[1], px[2]], bg) <= max_l1 {
        visited[idx] = 1;
        queue.push(idx);
    }
}

/// Returns the mode color if a clear majority exists, else the L1 medoid sample
/// (always picks a real observed pixel color, never invents blended colors).
fn mode_or_medoid(samples: &[u32]) -> u32 {
    if samples.len() == 1 {
        return samples[0];
    }
    let mut best_val = samples[0];
    let mut best_cnt = 0usize;
    for i in 0..samples.len() {
        let v = samples[i];
        let mut cnt = 1usize;
        for j in (i + 1)..samples.len() {
            if samples[j] == v {
                cnt += 1;
            }
        }
        if cnt > best_cnt {
            best_cnt = cnt;
            best_val = v;
        }
    }
    if best_cnt * 2 >= samples.len() || best_cnt >= 2 {
        return best_val;
    }

    // Fallback: pick real sample minimizing sum of L1 distances to other samples.
    let mut medoid = samples[0];
    let mut best_dist = u64::MAX;
    for &a in samples {
        let pa = unpack_rgba(a);
        let mut sum = 0u64;
        for &b in samples {
            let pb = unpack_rgba(b);
            sum += rgb_dist_l1([pa[0], pa[1], pa[2]], [pb[0], pb[1], pb[2]]) as u64;
        }
        if sum < best_dist {
            best_dist = sum;
            medoid = a;
        }
    }
    medoid
}

/// Pure-integer 5-5-5 RGB histogram popularity quantizer to `max_colors` opaque colors.
pub fn quantize_image_inplace(img: &mut RgbaImage, max_colors: usize) {
    let palette = build_quantized_palette(&[img], max_colors);
    if palette.is_empty() {
        return;
    }
    let total = img.width * img.height;
    for i in 0..total {
        let base = i * 4;
        if img.data[base + 3] == 0 {
            continue;
        }
        let rgb = [img.data[base], img.data[base + 1], img.data[base + 2]];
        let best = nearest_palette_color(rgb, &palette);
        img.data[base] = best[0];
        img.data[base + 1] = best[1];
        img.data[base + 2] = best[2];
        img.data[base + 3] = 255;
    }
}

pub fn build_quantized_palette(frames: &[&RgbaImage], max_colors: usize) -> Vec<[u8; 3]> {
    // 32x32x32 = 32768 buckets (5 bits per channel).
    let mut counts = vec![0u32; 32768];
    let mut sum_r = vec![0u64; 32768];
    let mut sum_g = vec![0u64; 32768];
    let mut sum_b = vec![0u64; 32768];

    for img in frames {
        let total = img.width * img.height;
        for i in 0..total {
            let base = i * 4;
            if img.data[base + 3] == 0 {
                continue;
            }
            let r = img.data[base] as usize;
            let g = img.data[base + 1] as usize;
            let b = img.data[base + 2] as usize;
            let idx = ((r >> 3) << 10) | ((g >> 3) << 5) | (b >> 3);
            counts[idx] += 1;
            sum_r[idx] += r as u64;
            sum_g[idx] += g as u64;
            sum_b[idx] += b as u64;
        }
    }

    let mut active: Vec<(u32, usize)> = Vec::new();
    for idx in 0..32768 {
        if counts[idx] > 0 {
            active.push((counts[idx], idx));
        }
    }
    // Selection of top `max_colors` by frequency descending (pure integer, no std sort dependency).
    let take_n = active.len().min(max_colors);
    for i in 0..take_n {
        let mut best_j = i;
        let mut best_c = active[i].0;
        let mut j = i + 1;
        while j < active.len() {
            if active[j].0 > best_c {
                best_c = active[j].0;
                best_j = j;
            }
            j += 1;
        }
        if best_j != i {
            let tmp = active[i];
            active[i] = active[best_j];
            active[best_j] = tmp;
        }
    }

    let mut pal = Vec::with_capacity(take_n);
    for i in 0..take_n {
        let (cnt, idx) = active[i];
        let c = cnt as u64;
        pal.push([
            ((sum_r[idx] + c / 2) / c) as u8,
            ((sum_g[idx] + c / 2) / c) as u8,
            ((sum_b[idx] + c / 2) / c) as u8,
        ]);
    }
    pal
}

#[inline]
pub fn nearest_palette_color(rgb: [u8; 3], palette: &[[u8; 3]]) -> [u8; 3] {
    let mut best = palette[0];
    let mut best_d = u32::MAX;
    for &c in palette {
        let dr = (rgb[0] as i32) - (c[0] as i32);
        let dg = (rgb[1] as i32) - (c[1] as i32);
        let db = (rgb[2] as i32) - (c[2] as i32);
        let d = (dr * dr + dg * dg + db * db) as u32;
        if d < best_d {
            best_d = d;
            best = c;
            if d == 0 {
                break;
            }
        }
    }
    best
}
