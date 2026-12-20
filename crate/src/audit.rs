// SPDX-License-Identifier: MIT
// Pure-integer pixel-art QA audit: virtual grid pitch detection, block purity,
// mixel leak rate, semi-alpha pixel count, and unique opaque color count.

use crate::img::{pack_rgba, push_fixed2, push_u64, RgbaImage};

#[derive(Clone, Debug)]
pub struct PitchEstimate {
    pub pitch: usize,
    pub phase_x: usize,
    pub phase_y: usize,
}

#[derive(Clone, Debug)]
pub struct AuditReport {
    pub width: usize,
    pub height: usize,
    pub detected_pitch: usize,
    pub phase_x: usize,
    pub phase_y: usize,
    pub native_width: usize,
    pub native_height: usize,
    pub block_purity_x100: u64, // e.g., 10000 => 100.00%
    pub mixel_leak_x100: u64,   // e.g., 0 => 0.00%
    pub semi_alpha_px: u64,
    pub opaque_px: u64,
    pub transparent_px: u64,
    pub palette_count: usize,
    pub pass: bool,
}

#[inline]
fn px_diff_l1(a: [u8; 4], b: [u8; 4]) -> u64 {
    let dr = if a[0] >= b[0] { a[0] - b[0] } else { b[0] - a[0] } as u64;
    let dg = if a[1] >= b[1] { a[1] - b[1] } else { b[1] - a[1] } as u64;
    let db = if a[2] >= b[2] { a[2] - b[2] } else { b[2] - a[2] } as u64;
    let da = if a[3] >= b[3] { a[3] - b[3] } else { b[3] - a[3] } as u64;
    dr + dg + db + da
}

/// Detects the dominant integer virtual-pixel pitch (1..=max_pitch) and phase offsets
/// using 1D horizontal & vertical boundary-energy contrast in pure integer math.
pub fn detect_pitch(img: &RgbaImage, max_pitch: usize) -> PitchEstimate {
    let w = img.width;
    let h = img.height;
    let max_p = max_pitch.min(w / 4).min(h / 4).min(32);
    if max_p < 2 {
        return PitchEstimate {
            pitch: 1,
            phase_x: 0,
            phase_y: 0,
        };
    }

    // Horizontal boundary energy at x = 1..w-1 (transition between x-1 and x).
    let mut col_e = vec![0u64; w];
    for y in 0..h {
        let mut prev = img.get(0, y);
        for x in 1..w {
            let cur = img.get(x, y);
            col_e[x] += px_diff_l1(prev, cur);
            prev = cur;
        }
    }

    // Vertical boundary energy at y = 1..h-1 (transition between y-1 and y).
    let mut row_e = vec![0u64; h];
    for y in 1..h {
        let mut sum = 0u64;
        for x in 0..w {
            sum += px_diff_l1(img.get(x, y - 1), img.get(x, y));
        }
        row_e[y] = sum;
    }

    let total_col: u64 = col_e.iter().copied().sum();
    let total_row: u64 = row_e.iter().copied().sum();
    if total_col == 0 && total_row == 0 {
        return PitchEstimate {
            pitch: 1,
            phase_x: 0,
            phase_y: 0,
        };
    }

    let mut best_p = 1usize;
    let mut best_px = 0usize;
    let mut best_py = 0usize;
    let mut best_score = 0u64; // boundary share minus expected uniform share (1/p), in basis points

    for p in 2..=max_p {
        let (ph_x, share_x) = best_phase_share(&col_e, p, total_col);
        let (ph_y, share_y) = best_phase_share(&row_e, p, total_row);

        // Expected share if edges were uniform is 10000 / p.
        // True pitch p concentrates almost all transitions onto boundary phase (share >> 10000/p).
        let expected = 10000u64 / (p as u64);
        let avg_share = (share_x + share_y) / 2;
        if avg_share <= expected {
            continue;
        }
        let excess = avg_share - expected;

        // Avoid selecting harmonics (2*p, 3*p) over fundamental pitch p:
        // If share at p is already near 100%, a smaller p with nearly equal share wins.
        // Excess normalized against (10000 - expected) yields contrast in [0..10000].
        let denom = 10000u64 - expected;
        let contrast = if denom > 0 {
            (excess * 10000) / denom
        } else {
            0
        };

        // Require meaningful grid alignment (> 35% contrast above random).
        if contrast < 3500 {
            continue;
        }

        // If `p` is a clean multiple of the current best (e.g. 2 -> 4 -> 8 on an 8x sprite),
        // prefer the larger fundamental block pitch when its boundary contrast stays equally high.
        // Otherwise only replace when contrast clearly improves.
        let is_multiple = best_p > 1 && (p % best_p == 0);
        if contrast > best_score + 200 || (is_multiple && contrast + 150 >= best_score) {
            best_score = contrast;
            best_p = p;
            best_px = ph_x;
            best_py = ph_y;
        }
    }

    PitchEstimate {
        pitch: best_p,
        phase_x: best_px,
        phase_y: best_py,
    }
}

fn best_phase_share(profile: &[u64], p: usize, total: u64) -> (usize, u64) {
    if total == 0 {
        return (0, 0);
    }
    let mut best_off = 0usize;
    let mut best_sum = 0u64;
    for off in 0..p {
        let mut s = 0u64;
        let mut idx = off;
        while idx < profile.len() {
            s += profile[idx];
            idx += p;
        }
        if s > best_sum {
            best_sum = s;
            best_off = off;
        }
    }
    let share_bps = (best_sum * 10000) / total;
    (best_off, share_bps)
}

pub fn audit_image(img: &RgbaImage, forced_pitch: Option<usize>) -> AuditReport {
    let w = img.width;
    let h = img.height;

    let mut opaque_px = 0u64;
    let mut transparent_px = 0u64;
    let mut semi_alpha_px = 0u64;

    // Count unique opaque colors with a compact open-addressing hash set (resized dynamically).
    let mut color_set = ColorSet::new(1024);

    let total = w * h;
    for i in 0..total {
        let b = i * 4;
        let a = img.data[b + 3];
        if a == 0 {
            transparent_px += 1;
        } else if a == 255 {
            opaque_px += 1;
            let key = ((img.data[b] as u32) << 16)
                | ((img.data[b + 1] as u32) << 8)
                | (img.data[b + 2] as u32);
            color_set.insert(key);
        } else {
            semi_alpha_px += 1;
            let key = ((img.data[b] as u32) << 16)
                | ((img.data[b + 1] as u32) << 8)
                | (img.data[b + 2] as u32);
            color_set.insert(key);
        }
    }

    let est = match forced_pitch {
        Some(p) if p >= 1 => PitchEstimate {
            pitch: p,
            phase_x: 0,
            phase_y: 0,
        },
        _ => detect_pitch(img, 32),
    };

    let p = est.pitch;
    let px_off = est.phase_x;
    let py_off = est.phase_y;
    let cols = if w > px_off { (w - px_off) / p } else { 0 };
    let rows = if h > py_off { (h - py_off) / p } else { 0 };

    let (block_purity_x100, mixel_leak_x100) = if p <= 1 || cols == 0 || rows == 0 {
        (10000u64, 0u64)
    } else {
        let mut total_blocks = 0u64;
        let mut pure_blocks = 0u64;
        let mut active_px = 0u64;
        let mut deviate_px = 0u64;
        let mut cell_buf = Vec::with_capacity(p * p);

        for cy in 0..rows {
            let y0 = py_off + cy * p;
            for cx in 0..cols {
                let x0 = px_off + cx * p;
                cell_buf.clear();
                let mut any_visible = false;
                for dy in 0..p {
                    for dx in 0..p {
                        let c = img.get(x0 + dx, y0 + dy);
                        let packed = if c[3] == 0 { 0u32 } else { pack_rgba(c) };
                        if c[3] > 0 {
                            any_visible = true;
                        }
                        cell_buf.push(packed);
                    }
                }
                total_blocks += 1;
                let first = cell_buf[0];
                let mut all_same = true;
                for &v in &cell_buf[1..] {
                    if v != first {
                        all_same = false;
                        break;
                    }
                }
                if all_same {
                    pure_blocks += 1;
                    if any_visible {
                        active_px += (p * p) as u64;
                    }
                } else {
                    let mode_count = max_frequency(&cell_buf);
                    if any_visible {
                        let cell_n = (p * p) as u64;
                        active_px += cell_n;
                        deviate_px += cell_n - (mode_count as u64);
                    }
                }
            }
        }

        let purity = if total_blocks > 0 {
            (pure_blocks * 10000 + total_blocks / 2) / total_blocks
        } else {
            10000
        };
        let leak = if active_px > 0 {
            (deviate_px * 10000 + active_px / 2) / active_px
        } else {
            0
        };
        (purity, leak)
    };

    let pass = semi_alpha_px == 0 && block_purity_x100 >= 9950 && mixel_leak_x100 <= 50;

    AuditReport {
        width: w,
        height: h,
        detected_pitch: p,
        phase_x: px_off,
        phase_y: py_off,
        native_width: cols.max(1),
        native_height: rows.max(1),
        block_purity_x100,
        mixel_leak_x100,
        semi_alpha_px,
        opaque_px,
        transparent_px,
        palette_count: color_set.len,
        pass,
    }
}

fn max_frequency(vals: &[u32]) -> usize {
    let mut best = 0usize;
    let n = vals.len();
    for i in 0..n {
        let v = vals[i];
        let mut cnt = 1usize;
        for j in (i + 1)..n {
            if vals[j] == v {
                cnt += 1;
            }
        }
        if cnt > best {
            best = cnt;
        }
    }
    best
}

pub fn format_audit_json(file_label: &str, r: &AuditReport, file_bytes: usize) -> String {
    let mut s = String::with_capacity(320);
    s.push_str("{\"file\":\"");
    push_json_escaped(&mut s, file_label);
    s.push_str("\",\"width\":");
    push_u64(&mut s, r.width as u64);
    s.push_str(",\"height\":");
    push_u64(&mut s, r.height as u64);
    s.push_str(",\"detectedPitchPx\":");
    push_u64(&mut s, r.detected_pitch as u64);
    s.push_str(",\"phaseOffset\":[");
    push_u64(&mut s, r.phase_x as u64);
    s.push(',');
    push_u64(&mut s, r.phase_y as u64);
    s.push_str("],\"nativeGrid\":[");
    push_u64(&mut s, r.native_width as u64);
    s.push(',');
    push_u64(&mut s, r.native_height as u64);
    s.push_str("],\"blockPurityPct\":");
    push_fixed2(&mut s, r.block_purity_x100);
    s.push_str(",\"mixelLeakPct\":");
    push_fixed2(&mut s, r.mixel_leak_x100);
    s.push_str(",\"semiAlphaPx\":");
    push_u64(&mut s, r.semi_alpha_px);
    s.push_str(",\"opaquePx\":");
    push_u64(&mut s, r.opaque_px);
    s.push_str(",\"transparentPx\":");
    push_u64(&mut s, r.transparent_px);
    s.push_str(",\"paletteCount\":");
    push_u64(&mut s, r.palette_count as u64);
    s.push_str(",\"bytes\":");
    push_u64(&mut s, file_bytes as u64);
    s.push_str(",\"pass\":");
    s.push_str(if r.pass { "true" } else { "false" });
    s.push_str("}\n");
    s
}

pub fn push_json_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
}

struct ColorSet {
    keys: Vec<u32>,
    used: Vec<u8>,
    len: usize,
}

impl ColorSet {
    fn new(cap_pow2: usize) -> Self {
        Self {
            keys: vec![0u32; cap_pow2],
            used: vec![0u8; cap_pow2],
            len: 0,
        }
    }

    fn insert(&mut self, key: u32) {
        if (self.len + 1) * 10 >= self.keys.len() * 7 {
            self.grow();
        }
        let mask = self.keys.len() - 1;
        let mut idx = mix_u32(key) & mask;
        loop {
            if self.used[idx] == 0 {
                self.used[idx] = 1;
                self.keys[idx] = key;
                self.len += 1;
                return;
            }
            if self.keys[idx] == key {
                return;
            }
            idx = (idx + 1) & mask;
        }
    }

    fn grow(&mut self) {
        let new_cap = self.keys.len() * 2;
        let mut next = ColorSet::new(new_cap);
        for i in 0..self.keys.len() {
            if self.used[i] != 0 {
                next.insert(self.keys[i]);
            }
        }
        *self = next;
    }
}

#[inline]
fn mix_u32(mut x: u32) -> usize {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352Du32);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68Bu32);
    x ^= x >> 16;
    x as usize
}
