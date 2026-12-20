// SPDX-License-Identifier: MIT
// Greedy 2D rectangle RLE-merged minimal SVG exporter for pixel art.
// Groups pixels by color and merges maximal horizontal+vertical rectangles into one
// crisp <path fill="#RRGGBB" d="M...h...v...h-...z"/> per color.

use crate::img::{pack_rgba, push_fixed2, push_hex_byte, push_u64, unpack_rgba, RgbaImage};

pub fn encode_svg(img: &RgbaImage, scale: usize) -> Result<String, String> {
    if img.width == 0 || img.height == 0 {
        return Err(String::from("cannot export empty image to SVG"));
    }
    let s = if scale == 0 { 1 } else { scale };
    let w = img.width;
    let h = img.height;

    // Collect unique visible RGBA colors and sort by frequency descending.
    let mut colors: Vec<(u32, u32)> = Vec::new(); // (packed_rgba, count)
    let mut idx_map = ColorIndexMap::new(1024);

    for y in 0..h {
        for x in 0..w {
            let px = img.get(x, y);
            if px[3] == 0 {
                continue;
            }
            let key = pack_rgba(px);
            let ci = idx_map.get_or_insert(key, &mut colors);
            colors[ci].1 += 1;
        }
    }

    // Build per-pixel color index grid (-1 = transparent, else index into `colors`).
    let mut grid = vec![-1i32; w * h];
    for y in 0..h {
        for x in 0..w {
            let px = img.get(x, y);
            if px[3] == 0 {
                continue;
            }
            let key = pack_rgba(px);
            if let Some(ci) = idx_map.get(key) {
                grid[y * w + x] = ci as i32;
            }
        }
    }

    // Build per-color SVG path commands via single-pass greedy 2D rectangle merging.
    let mut paths: Vec<String> = vec![String::new(); colors.len()];
    let mut consumed = vec![0u8; w * h];

    for y in 0..h {
        for x in 0..w {
            let pos = y * w + x;
            let ci = grid[pos];
            if ci < 0 || consumed[pos] != 0 {
                continue;
            }
            // Extend horizontally as far as possible.
            let mut rw = 1usize;
            while x + rw < w && grid[y * w + x + rw] == ci && consumed[y * w + x + rw] == 0 {
                rw += 1;
            }
            // Extend vertically while the full run [x..x+rw) matches ci and is unconsumed.
            let mut rh = 1usize;
            'vert: while y + rh < h {
                let row_off = (y + rh) * w + x;
                for dx in 0..rw {
                    if grid[row_off + dx] != ci || consumed[row_off + dx] != 0 {
                        break 'vert;
                    }
                }
                rh += 1;
            }
            // Mark rectangle consumed.
            for dy in 0..rh {
                let row_off = (y + dy) * w + x;
                for dx in 0..rw {
                    consumed[row_off + dx] = 1;
                }
            }
            // Append compact relative path sub-command: M x y h rw v rh h -rw z
            let d = &mut paths[ci as usize];
            d.push('M');
            push_u64(d, x as u64);
            d.push(' ');
            push_u64(d, y as u64);
            d.push('h');
            push_u64(d, rw as u64);
            d.push('v');
            push_u64(d, rh as u64);
            d.push_str("h-");
            push_u64(d, rw as u64);
            d.push('z');
        }
    }

    let mut out = String::with_capacity(colors.len() * 64 + 160);
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 ");
    push_u64(&mut out, w as u64);
    out.push(' ');
    push_u64(&mut out, h as u64);
    out.push_str("\" width=\"");
    push_u64(&mut out, (w * s) as u64);
    out.push_str("\" height=\"");
    push_u64(&mut out, (h * s) as u64);
    out.push_str("\" shape-rendering=\"crispEdges\">");

    for (ci, &(packed, _)) in colors.iter().enumerate() {
        let d = &paths[ci];
        if d.is_empty() {
            continue;
        }
        let [r, g, b, a] = unpack_rgba(packed);
        out.push_str("<path fill=\"#");
        push_hex_byte(&mut out, r);
        push_hex_byte(&mut out, g);
        push_hex_byte(&mut out, b);
        out.push('"');
        if a < 255 {
            out.push_str(" fill-opacity=\"");
            let op_x100 = ((a as u64) * 100 + 127) / 255;
            push_fixed2(&mut out, op_x100);
            out.push('"');
        }
        out.push_str(" d=\"");
        out.push_str(d);
        out.push_str("\"/>");
    }

    out.push_str("</svg>\n");
    Ok(out)
}

struct ColorIndexMap {
    keys: Vec<u32>,
    vals: Vec<u32>, // 0 = empty, else index + 1
    len: usize,
}

impl ColorIndexMap {
    fn new(cap_pow2: usize) -> Self {
        Self {
            keys: vec![0u32; cap_pow2],
            vals: vec![0u32; cap_pow2],
            len: 0,
        }
    }

    fn get(&self, key: u32) -> Option<usize> {
        let mask = self.keys.len() - 1;
        let mut h = mix(key) & mask;
        loop {
            let v = self.vals[h];
            if v == 0 {
                return None;
            }
            if self.keys[h] == key {
                return Some((v - 1) as usize);
            }
            h = (h + 1) & mask;
        }
    }

    fn get_or_insert(&mut self, key: u32, colors: &mut Vec<(u32, u32)>) -> usize {
        if (self.len + 1) * 10 >= self.keys.len() * 7 {
            self.grow();
        }
        let mask = self.keys.len() - 1;
        let mut h = mix(key) & mask;
        loop {
            let v = self.vals[h];
            if v == 0 {
                let idx = colors.len();
                colors.push((key, 0));
                self.keys[h] = key;
                self.vals[h] = (idx as u32) + 1;
                self.len += 1;
                return idx;
            }
            if self.keys[h] == key {
                return (v - 1) as usize;
            }
            h = (h + 1) & mask;
        }
    }

    fn grow(&mut self) {
        let new_cap = self.keys.len() * 2;
        let mut next = ColorIndexMap::new(new_cap);
        for i in 0..self.keys.len() {
            if self.vals[i] != 0 {
                let key = self.keys[i];
                let val = self.vals[i];
                let mask = next.keys.len() - 1;
                let mut h = mix(key) & mask;
                while next.vals[h] != 0 {
                    h = (h + 1) & mask;
                }
                next.keys[h] = key;
                next.vals[h] = val;
                next.len += 1;
            }
        }
        *self = next;
    }
}

#[inline]
fn mix(mut x: u32) -> usize {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352Du32);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68Bu32);
    x ^= x >> 16;
    x as usize
}
