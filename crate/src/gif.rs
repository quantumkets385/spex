// SPDX-License-Identifier: MIT
// Pure-integer transparent looping GIF89a encoder with variable-width LZW compression.
// Supports NETSCAPE2.0 looping, GCE transparency (index 0), disposal=2 (restore-to-bg),
// exact palette preservation when <= 255 opaque colors, and 5-5-5 quantization otherwise.

use crate::img::RgbaImage;
use crate::snap::{build_quantized_palette, nearest_palette_color};

pub struct GifOptions {
    pub delay_cs: u16, // centiseconds (1/100 s), e.g., 12 => ~8.3 fps
    pub loop_count: u16, // 0 = infinite loop
}

impl Default for GifOptions {
    fn default() -> Self {
        Self {
            delay_cs: 12,
            loop_count: 0,
        }
    }
}

pub fn encode_gif(frames: &[&RgbaImage], opts: &GifOptions) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err(String::from("gif requires at least one frame"));
    }
    let width = frames[0].width;
    let height = frames[0].height;
    if width == 0 || height == 0 || width > 65535 || height > 65535 {
        return Err(String::from("invalid GIF dimensions"));
    }
    for f in frames {
        if f.width != width || f.height != height {
            return Err(String::from("all GIF frames must share identical dimensions"));
        }
    }

    // Build global palette: index 0 reserved for transparency.
    let opaque_colors = collect_global_palette(frames);
    let used_entries = 1 + opaque_colors.len(); // index 0 + opaque colors (<= 256)
    let mut table_bits = 1usize; // power of 2: 2^(table_bits) >= used_entries
    while (1usize << table_bits) < used_entries && table_bits < 8 {
        table_bits += 1;
    }
    let table_size = 1usize << table_bits;
    let min_code_size: u8 = if table_bits < 2 { 2 } else { table_bits as u8 };

    let mut out = Vec::with_capacity(frames.len() * (width * height / 3 + 64) + 1024);

    // Header
    out.extend_from_slice(b"GIF89a");

    // Logical Screen Descriptor
    push_le_u16(&mut out, width as u16);
    push_le_u16(&mut out, height as u16);
    // Global Color Table Flag (0x80) | Color Resolution (7<<4) | Size of GCT (table_bits - 1)
    let packed = 0x80u8 | (7u8 << 4) | ((table_bits - 1) as u8);
    out.push(packed);
    out.push(0u8); // background color index = 0 (transparent)
    out.push(0u8); // pixel aspect ratio

    // Global Color Table (index 0 = transparent placeholder black)
    out.push(0u8);
    out.push(0u8);
    out.push(0u8);
    for c in &opaque_colors {
        out.push(c[0]);
        out.push(c[1]);
        out.push(c[2]);
    }
    for _ in used_entries..table_size {
        out.push(0u8);
        out.push(0u8);
        out.push(0u8);
    }

    // NETSCAPE2.0 Application Extension (for animated multi-frame GIFs)
    if frames.len() > 1 {
        out.push(0x21);
        out.push(0xFF);
        out.push(11);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.push(3);
        out.push(1);
        push_le_u16(&mut out, opts.loop_count);
        out.push(0);
    }

    // Lookup hash table for fast exact RGB -> palette index mapping.
    let mut pal_map = PaletteMap::from_colors(&opaque_colors);
    let mut frame_indices = vec![0u8; width * height];

    for f in frames {
        // Map pixels to palette indices.
        for i in 0..(width * height) {
            let b = i * 4;
            if f.data[b + 3] < 128 {
                frame_indices[i] = 0;
            } else {
                let rgb = [f.data[b], f.data[b + 1], f.data[b + 2]];
                let idx = match pal_map.get(rgb) {
                    Some(k) => k,
                    None => {
                        let nearest = nearest_palette_color(rgb, &opaque_colors);
                        pal_map.get(nearest).unwrap_or(1)
                    }
                };
                frame_indices[i] = idx;
            }
        }

        // Graphic Control Extension: disposal=2 (restore to background) + transparent flag=1
        out.push(0x21);
        out.push(0xF9);
        out.push(4);
        out.push(0x09); // disposal 2 (0b010 << 2 = 0x08) | transparency flag (0x01)
        push_le_u16(&mut out, opts.delay_cs);
        out.push(0u8); // transparent color index 0
        out.push(0u8); // block terminator

        // Image Descriptor
        out.push(0x2C);
        push_le_u16(&mut out, 0);
        push_le_u16(&mut out, 0);
        push_le_u16(&mut out, width as u16);
        push_le_u16(&mut out, height as u16);
        out.push(0u8); // no local color table, non-interlaced

        // LZW Minimum Code Size + Sub-blocks
        out.push(min_code_size);
        lzw_encode(&frame_indices, min_code_size, &mut out);
        out.push(0u8); // sub-block terminator
    }

    // GIF Trailer
    out.push(0x3B);
    Ok(out)
}

fn push_le_u16(out: &mut Vec<u8>, v: u16) {
    out.push((v & 0xFF) as u8);
    out.push(((v >> 8) & 0xFF) as u8);
}

fn collect_global_palette(frames: &[&RgbaImage]) -> Vec<[u8; 3]> {
    // Fast path: collect exact unique opaque colors if <= 255.
    let mut colors: Vec<[u8; 3]> = Vec::new();
    let mut ht_keys = [0u32; 512];
    let mut ht_used = [0u8; 512];
    let mut overflow = false;

    'outer: for f in frames {
        let total = f.width * f.height;
        for i in 0..total {
            let b = i * 4;
            if f.data[b + 3] < 128 {
                continue;
            }
            let r = f.data[b];
            let g = f.data[b + 1];
            let bl = f.data[b + 2];
            let key = ((r as u32) << 16) | ((g as u32) << 8) | (bl as u32);
            let mut h = hash_rgb(key) & 511;
            loop {
                if ht_used[h] == 0 {
                    if colors.len() >= 255 {
                        overflow = true;
                        break 'outer;
                    }
                    ht_used[h] = 1;
                    ht_keys[h] = key;
                    colors.push([r, g, bl]);
                    break;
                }
                if ht_keys[h] == key {
                    break;
                }
                h = (h + 1) & 511;
            }
        }
    }

    if !overflow {
        if colors.is_empty() {
            colors.push([0, 0, 0]);
        }
        return colors;
    }

    let q = build_quantized_palette(frames, 255);
    if q.is_empty() {
        vec![[0, 0, 0]]
    } else {
        q
    }
}

struct PaletteMap {
    keys: [u32; 512],
    vals: [u8; 512], // 0 = empty, else palette index (1..=255)
}

impl PaletteMap {
    fn from_colors(colors: &[[u8; 3]]) -> Self {
        let mut m = Self {
            keys: [0u32; 512],
            vals: [0u8; 512],
        };
        for (i, &c) in colors.iter().enumerate() {
            let key = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
            let mut h = hash_rgb(key) & 511;
            while m.vals[h] != 0 {
                if m.keys[h] == key {
                    break;
                }
                h = (h + 1) & 511;
            }
            m.keys[h] = key;
            m.vals[h] = (i + 1) as u8;
        }
        m
    }

    #[inline]
    fn get(&mut self, rgb: [u8; 3]) -> Option<u8> {
        let key = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | (rgb[2] as u32);
        let mut h = hash_rgb(key) & 511;
        loop {
            let v = self.vals[h];
            if v == 0 {
                return None;
            }
            if self.keys[h] == key {
                return Some(v);
            }
            h = (h + 1) & 511;
        }
    }
}

#[inline]
fn hash_rgb(mut x: u32) -> usize {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352Du32);
    x ^= x >> 15;
    x as usize
}

struct LzwBitWriter {
    bit_buf: u32,
    bit_cnt: u8,
    sub: [u8; 255],
    sub_len: usize,
}

impl LzwBitWriter {
    fn new() -> Self {
        Self {
            bit_buf: 0,
            bit_cnt: 0,
            sub: [0u8; 255],
            sub_len: 0,
        }
    }

    #[inline]
    fn emit(&mut self, code: u16, bits: u8, out: &mut Vec<u8>) {
        self.bit_buf |= (code as u32) << self.bit_cnt;
        self.bit_cnt += bits;
        while self.bit_cnt >= 8 {
            self.sub[self.sub_len] = (self.bit_buf & 0xFF) as u8;
            self.sub_len += 1;
            self.bit_buf >>= 8;
            self.bit_cnt -= 8;
            if self.sub_len == 255 {
                out.push(255u8);
                out.extend_from_slice(&self.sub);
                self.sub_len = 0;
            }
        }
    }

    fn flush(&mut self, out: &mut Vec<u8>) {
        if self.bit_cnt > 0 {
            self.sub[self.sub_len] = (self.bit_buf & 0xFF) as u8;
            self.sub_len += 1;
            self.bit_buf = 0;
            self.bit_cnt = 0;
        }
        if self.sub_len > 0 {
            out.push(self.sub_len as u8);
            out.extend_from_slice(&self.sub[..self.sub_len]);
            self.sub_len = 0;
        }
    }
}

/// Variable-width GIF LZW encoder using a fixed-size open-addressing hash table
/// (8192 slots, zero per-frame allocations, clear code reset at 4096).
fn lzw_encode(indices: &[u8], min_code_size: u8, out: &mut Vec<u8>) {
    const HT_SIZE: usize = 8192;
    const HT_MASK: usize = HT_SIZE - 1;
    const MAX_CODE: u16 = 4096;

    let clear_code: u16 = 1u16 << min_code_size;
    let eoi_code: u16 = clear_code + 1;

    let mut ht_keys = [0u32; HT_SIZE]; // (prefix << 8) | suffix
    let mut ht_vals = [0u16; HT_SIZE]; // 0 = empty, else code
    let mut ht_gen = [0u32; HT_SIZE];  // generation stamp for O(1) table clear
    let mut gen: u32 = 1;

    let mut code_size: u8 = min_code_size + 1;
    let mut next_code: u16 = eoi_code + 1;
    let mut bw = LzwBitWriter::new();

    bw.emit(clear_code, code_size, out);

    if indices.is_empty() {
        bw.emit(eoi_code, code_size, out);
    } else {
        let mut prefix: u16 = indices[0] as u16;
        for &sym in &indices[1..] {
            let k: u32 = ((prefix as u32) << 8) | (sym as u32);
            let mut h = (((k.wrapping_mul(2654435761u32)) >> 19) as usize) & HT_MASK;
            let mut found: u16 = 0;
            loop {
                if ht_gen[h] != gen {
                    break;
                }
                if ht_keys[h] == k {
                    found = ht_vals[h];
                    break;
                }
                h = (h + 1) & HT_MASK;
            }

            if found != 0 {
                prefix = found;
            } else {
                bw.emit(prefix, code_size, out);
                if next_code < MAX_CODE {
                    ht_gen[h] = gen;
                    ht_keys[h] = k;
                    ht_vals[h] = next_code;
                    if next_code == (1u16 << code_size) && code_size < 12 {
                        code_size += 1;
                    }
                    next_code += 1;
                } else {
                    bw.emit(clear_code, code_size, out);
                    gen = gen.wrapping_add(1);
                    if gen == 0 {
                        let mut zi = 0usize;
                        while zi < HT_SIZE {
                            ht_gen[zi] = 0;
                            zi += 1;
                        }
                        gen = 1;
                    }
                    code_size = min_code_size + 1;
                    next_code = eoi_code + 1;
                }
                prefix = sym as u16;
            }
        }
        bw.emit(prefix, code_size, out);
        bw.emit(eoi_code, code_size, out);
    }

    bw.flush(out);
}
