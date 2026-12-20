// SPDX-License-Identifier: MIT
// Pure-integer PNG decoder & encoder built on verified zlib.
// Supports decoding bit-depth 1/2/4/8 across Gray, RGB, Indexed (PLTE+tRNS), GrayAlpha, RGBA.
// Encodes automatically as compact Indexed (PLTE+tRNS) when <= 256 unique RGBA colors, else RGBA.

use crate::crc::crc32_chunk;
use crate::img::{pack_rgba, unpack_rgba, RgbaImage};
use crate::zlib_codec::{zlib_compress, zlib_decompress};

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const MAX_DIM: usize = 16384;

fn read_be_u32(b: &[u8], off: usize) -> u32 {
    ((b[off] as u32) << 24)
        | ((b[off + 1] as u32) << 16)
        | ((b[off + 2] as u32) << 8)
        | (b[off + 3] as u32)
}

fn push_be_u32(out: &mut Vec<u8>, v: u32) {
    out.push(((v >> 24) & 0xFF) as u8);
    out.push(((v >> 16) & 0xFF) as u8);
    out.push(((v >> 8) & 0xFF) as u8);
    out.push((v & 0xFF) as u8);
}

fn write_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    push_be_u32(out, data.len() as u32);
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let crc = crc32_chunk(ctype, data);
    push_be_u32(out, crc);
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let ia = a as i32;
    let ib = b as i32;
    let ic = c as i32;
    let p = ia + ib - ic;
    let pa = (p - ia).abs();
    let pb = (p - ib).abs();
    let pc = (p - ic).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    if bytes.len() < 8 || &bytes[0..8] != &PNG_SIG {
        return Err(String::from("invalid PNG signature"));
    }

    let mut pos = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut seen_ihdr = false;
    let mut plte: Vec<u8> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = read_be_u32(bytes, pos) as usize;
        let ctype = [
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(len)
            .ok_or_else(|| String::from("PNG chunk length overflow"))?;
        let crc_end = data_end
            .checked_add(4)
            .ok_or_else(|| String::from("PNG chunk CRC overflow"))?;
        if crc_end > bytes.len() {
            return Err(String::from("truncated PNG chunk"));
        }
        let data = &bytes[data_start..data_end];
        let stored_crc = read_be_u32(bytes, data_end);
        // Verify CRC on critical chunks (uppercase first byte) and tRNS.
        if (ctype[0] & 0x20) == 0 || &ctype == b"tRNS" {
            let calc = crc32_chunk(&ctype, data);
            if calc != stored_crc {
                return Err(String::from("PNG chunk CRC mismatch"));
            }
        }

        if &ctype == b"IHDR" {
            if len != 13 {
                return Err(String::from("invalid IHDR length"));
            }
            width = read_be_u32(data, 0) as usize;
            height = read_be_u32(data, 4) as usize;
            bit_depth = data[8];
            color_type = data[9];
            let compression = data[10];
            let filter_method = data[11];
            let interlace = data[12];
            if width == 0 || height == 0 || width > MAX_DIM || height > MAX_DIM {
                return Err(String::from("unsupported PNG dimensions"));
            }
            if compression != 0 || filter_method != 0 {
                return Err(String::from("unsupported PNG compression/filter method"));
            }
            if interlace != 0 {
                return Err(String::from("interlaced PNG not supported"));
            }
            seen_ihdr = true;
        } else if &ctype == b"PLTE" {
            plte.clear();
            plte.extend_from_slice(data);
        } else if &ctype == b"tRNS" {
            trns.clear();
            trns.extend_from_slice(data);
        } else if &ctype == b"IDAT" {
            idat.extend_from_slice(data);
        } else if &ctype == b"IEND" {
            break;
        }

        pos = crc_end;
    }

    if !seen_ihdr {
        return Err(String::from("missing IHDR chunk"));
    }

    let channels: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(String::from("unsupported PNG color type")),
    };

    if !(bit_depth == 8 || bit_depth == 16 || (bit_depth == 1 || bit_depth == 2 || bit_depth == 4)) {
        return Err(String::from("unsupported PNG bit depth"));
    }
    if (bit_depth < 8) && (color_type != 0 && color_type != 3) {
        return Err(String::from("invalid sub-byte bit depth for color type"));
    }
    if bit_depth == 16 && color_type == 3 {
        return Err(String::from("16-bit indexed PNG invalid"));
    }

    let bits_per_pixel = channels * (bit_depth as usize);
    let row_bytes = (width * bits_per_pixel + 7) / 8;
    let bpp = (bits_per_pixel + 7) / 8;
    let stride = row_bytes + 1;
    let expected_raw = stride
        .checked_mul(height)
        .ok_or_else(|| String::from("PNG raw buffer overflow"))?;

    let raw = zlib_decompress(&idat, expected_raw)?;
    if raw.len() != expected_raw {
        return Err(String::from("decompressed PNG length mismatch"));
    }

    let mut recon = vec![0u8; row_bytes * height];
    for y in 0..height {
        let ftype = raw[y * stride];
        let src_off = y * stride + 1;
        let dst_off = y * row_bytes;
        for x in 0..row_bytes {
            let filt = raw[src_off + x];
            let a = if x >= bpp { recon[dst_off + x - bpp] } else { 0 };
            let b = if y > 0 { recon[dst_off - row_bytes + x] } else { 0 };
            let c = if x >= bpp && y > 0 {
                recon[dst_off - row_bytes + x - bpp]
            } else {
                0
            };
            let val = match ftype {
                0 => filt,
                1 => filt.wrapping_add(a),
                2 => filt.wrapping_add(b),
                3 => filt.wrapping_add((((a as u16) + (b as u16)) >> 1) as u8),
                4 => filt.wrapping_add(paeth(a, b, c)),
                _ => return Err(String::from("invalid PNG filter type")),
            };
            recon[dst_off + x] = val;
        }
    }

    let mut img = RgbaImage::new(width, height);
    let trns_gray = if color_type == 0 && trns.len() >= 2 {
        Some(((trns[0] as u16) << 8) | (trns[1] as u16))
    } else {
        None
    };
    let trns_rgb = if color_type == 2 && trns.len() >= 6 {
        Some((
            ((trns[0] as u16) << 8) | (trns[1] as u16),
            ((trns[2] as u16) << 8) | (trns[3] as u16),
            ((trns[4] as u16) << 8) | (trns[5] as u16),
        ))
    } else {
        None
    };

    for y in 0..height {
        let row = &recon[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..width {
            let px = match (color_type, bit_depth) {
                (6, 8) => {
                    let i = x * 4;
                    [row[i], row[i + 1], row[i + 2], row[i + 3]]
                }
                (6, 16) => {
                    let i = x * 8;
                    [row[i], row[i + 2], row[i + 4], row[i + 6]]
                }
                (2, 8) => {
                    let i = x * 3;
                    let r = row[i];
                    let g = row[i + 1];
                    let b = row[i + 2];
                    let a = match trns_rgb {
                        Some((tr, tg, tb))
                            if tr == r as u16 && tg == g as u16 && tb == b as u16 =>
                        {
                            0
                        }
                        _ => 255,
                    };
                    [r, g, b, a]
                }
                (2, 16) => {
                    let i = x * 6;
                    let r16 = ((row[i] as u16) << 8) | (row[i + 1] as u16);
                    let g16 = ((row[i + 2] as u16) << 8) | (row[i + 3] as u16);
                    let b16 = ((row[i + 4] as u16) << 8) | (row[i + 5] as u16);
                    let a = match trns_rgb {
                        Some((tr, tg, tb)) if tr == r16 && tg == g16 && tb == b16 => 0,
                        _ => 255,
                    };
                    [row[i], row[i + 2], row[i + 4], a]
                }
                (4, 8) => {
                    let i = x * 2;
                    [row[i], row[i], row[i], row[i + 1]]
                }
                (4, 16) => {
                    let i = x * 4;
                    [row[i], row[i], row[i], row[i + 2]]
                }
                (0, 8) => {
                    let g = row[x];
                    let a = match trns_gray {
                        Some(tg) if tg == g as u16 => 0,
                        _ => 255,
                    };
                    [g, g, g, a]
                }
                (0, 16) => {
                    let i = x * 2;
                    let g16 = ((row[i] as u16) << 8) | (row[i + 1] as u16);
                    let a = match trns_gray {
                        Some(tg) if tg == g16 => 0,
                        _ => 255,
                    };
                    [row[i], row[i], row[i], a]
                }
                (0, d) => {
                    let v = extract_subbyte(row, x, d);
                    let maxv = (1u32 << d) - 1;
                    let g = ((v as u32 * 255 + maxv / 2) / maxv) as u8;
                    let a = match trns_gray {
                        Some(tg) if tg == v as u16 => 0,
                        _ => 255,
                    };
                    [g, g, g, a]
                }
                (3, d) => {
                    let idx = if d == 8 {
                        row[x] as usize
                    } else {
                        extract_subbyte(row, x, d) as usize
                    };
                    if idx * 3 + 2 >= plte.len() {
                        return Err(String::from("PNG palette index out of range"));
                    }
                    let a = if idx < trns.len() { trns[idx] } else { 255 };
                    [plte[idx * 3], plte[idx * 3 + 1], plte[idx * 3 + 2], a]
                }
                _ => return Err(String::from("unsupported PNG color/depth combination")),
            };
            img.set(x, y, px);
        }
    }

    Ok(img)
}

#[inline]
fn extract_subbyte(row: &[u8], x: usize, bit_depth: u8) -> u8 {
    let ppb = 8usize / (bit_depth as usize);
    let byte = row[x / ppb];
    let shift = (ppb - 1 - (x % ppb)) * (bit_depth as usize);
    let mask = ((1u16 << bit_depth) - 1) as u8;
    (byte >> shift) & mask
}

pub fn encode_png(img: &RgbaImage, level: u8, force_rgba: bool) -> Result<Vec<u8>, String> {
    if img.width == 0 || img.height == 0 {
        return Err(String::from("cannot encode empty image"));
    }

    // Check if image fits in an indexed palette (<= 256 unique RGBA colors).
    if !force_rgba {
        if let Some((palette, indices)) = try_build_indexed(img) {
            return encode_indexed_png(img.width, img.height, &palette, &indices, level);
        }
    }

    encode_rgba_png(img, level)
}

fn try_build_indexed(img: &RgbaImage) -> Option<(Vec<u32>, Vec<u8>)> {
    let mut palette: Vec<u32> = Vec::new();
    let total = img.width * img.height;
    let mut indices = vec![0u8; total];

    // Check if any transparent pixel exists so index 0 is canonical transparent (0,0,0,0).
    let mut has_transparent = false;
    for i in 0..total {
        if img.data[i * 4 + 3] == 0 {
            has_transparent = true;
            break;
        }
    }
    if has_transparent {
        palette.push(0u32);
    }

    // Small hash table (512 slots, open addressing) for O(1) lookup of up to 256 colors.
    let mut ht_keys = [0u32; 512];
    let mut ht_vals = [0u16; 512]; // 0 = empty, else index + 1
    if has_transparent {
        let mut h = hash_u32(0) & 511;
        while ht_vals[h] != 0 {
            h = (h + 1) & 511;
        }
        ht_keys[h] = 0;
        ht_vals[h] = 1;
    }

    for i in 0..total {
        let base = i * 4;
        let px = if img.data[base + 3] == 0 {
            [0, 0, 0, 0]
        } else {
            [
                img.data[base],
                img.data[base + 1],
                img.data[base + 2],
                img.data[base + 3],
            ]
        };
        let key = pack_rgba(px);
        let mut h = hash_u32(key) & 511;
        let idx = loop {
            let v = ht_vals[h];
            if v == 0 {
                if palette.len() >= 256 {
                    return None;
                }
                let new_idx = palette.len();
                palette.push(key);
                ht_keys[h] = key;
                ht_vals[h] = (new_idx as u16) + 1;
                break new_idx as u8;
            }
            if ht_keys[h] == key {
                break (v - 1) as u8;
            }
            h = (h + 1) & 511;
        };
        indices[i] = idx;
    }

    Some((palette, indices))
}

#[inline]
fn hash_u32(mut x: u32) -> usize {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352Du32);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68Bu32);
    x ^= x >> 16;
    x as usize
}

fn encode_indexed_png(
    width: usize,
    height: usize,
    palette: &[u32],
    indices: &[u8],
    level: u8,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(indices.len() / 2 + 128);
    out.extend_from_slice(&PNG_SIG);

    let mut ihdr = Vec::with_capacity(13);
    push_be_u32(&mut ihdr, width as u32);
    push_be_u32(&mut ihdr, height as u32);
    ihdr.push(8); // bit depth
    ihdr.push(3); // indexed color
    ihdr.push(0); // deflate
    ihdr.push(0); // adaptive filter
    ihdr.push(0); // non-interlaced
    write_chunk(&mut out, b"IHDR", &ihdr);

    let mut plte = Vec::with_capacity(palette.len() * 3);
    let mut trns_len = 0usize;
    for (i, &c) in palette.iter().enumerate() {
        let [r, g, b, a] = unpack_rgba(c);
        plte.push(r);
        plte.push(g);
        plte.push(b);
        if a < 255 {
            trns_len = i + 1;
        }
    }
    write_chunk(&mut out, b"PLTE", &plte);

    if trns_len > 0 {
        let mut trns = Vec::with_capacity(trns_len);
        for &c in &palette[..trns_len] {
            trns.push((c & 0xFF) as u8);
        }
        write_chunk(&mut out, b"tRNS", &trns);
    }

    // Filter 0 (None) is typically optimal for indexed pixel art.
    let mut raw = Vec::with_capacity((width + 1) * height);
    for y in 0..height {
        raw.push(0u8);
        raw.extend_from_slice(&indices[y * width..(y + 1) * width]);
    }

    let compressed = zlib_compress(&raw, level)?;
    write_chunk(&mut out, b"IDAT", &compressed);
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn encode_rgba_png(img: &RgbaImage, level: u8) -> Result<Vec<u8>, String> {
    let width = img.width;
    let height = img.height;
    let row_bytes = width * 4;

    let mut out = Vec::with_capacity(row_bytes * height / 2 + 128);
    out.extend_from_slice(&PNG_SIG);

    let mut ihdr = Vec::with_capacity(13);
    push_be_u32(&mut ihdr, width as u32);
    push_be_u32(&mut ihdr, height as u32);
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_chunk(&mut out, b"IHDR", &ihdr);

    // Per-row heuristic choosing between None(0), Sub(1), Up(2).
    let mut raw = Vec::with_capacity((row_bytes + 1) * height);
    let mut cand_sub = vec![0u8; row_bytes];
    let mut cand_up = vec![0u8; row_bytes];

    for y in 0..height {
        let cur = &img.data[y * row_bytes..(y + 1) * row_bytes];
        let prev = if y > 0 {
            Some(&img.data[(y - 1) * row_bytes..y * row_bytes])
        } else {
            None
        };

        let mut score_none = 0u64;
        let mut score_sub = 0u64;
        let mut score_up = 0u64;

        for x in 0..row_bytes {
            let v = cur[x];
            score_none += (v as i8).unsigned_abs() as u64;

            let a = if x >= 4 { cur[x - 4] } else { 0 };
            let sv = v.wrapping_sub(a);
            cand_sub[x] = sv;
            score_sub += (sv as i8).unsigned_abs() as u64;

            let b = match prev {
                Some(p) => p[x],
                None => 0,
            };
            let uv = v.wrapping_sub(b);
            cand_up[x] = uv;
            score_up += (uv as i8).unsigned_abs() as u64;
        }

        if score_sub <= score_none && score_sub <= score_up {
            raw.push(1u8);
            raw.extend_from_slice(&cand_sub);
        } else if score_up < score_none {
            raw.push(2u8);
            raw.extend_from_slice(&cand_up);
        } else {
            raw.push(0u8);
            raw.extend_from_slice(cur);
        }
    }

    let compressed = zlib_compress(&raw, level)?;
    write_chunk(&mut out, b"IDAT", &compressed);
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
