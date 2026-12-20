// SPDX-License-Identifier: MIT
// Core RGBA pixel buffer and pure-integer image utilities for spex.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: usize, height: usize) -> Self {
        let len = width.saturating_mul(height).saturating_mul(4);
        Self {
            width,
            height,
            data: vec![0u8; len],
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, px: [u8; 4]) {
        let i = (y * self.width + x) * 4;
        self.data[i] = px[0];
        self.data[i + 1] = px[1];
        self.data[i + 2] = px[2];
        self.data[i + 3] = px[3];
    }

    pub fn scale_nearest(&self, scale: usize) -> Result<Self, String> {
        if scale == 0 {
            return Err(String::from("scale must be >= 1"));
        }
        if scale == 1 {
            return Ok(self.clone());
        }
        let nw = self
            .width
            .checked_mul(scale)
            .ok_or_else(|| String::from("scaled width overflow"))?;
        let nh = self
            .height
            .checked_mul(scale)
            .ok_or_else(|| String::from("scaled height overflow"))?;
        let mut out = Self::new(nw, nh);
        for y in 0..self.height {
            for x in 0..self.width {
                let px = self.get(x, y);
                let by = y * scale;
                let bx = x * scale;
                for dy in 0..scale {
                    let row_base = ((by + dy) * nw + bx) * 4;
                    for dx in 0..scale {
                        let o = row_base + dx * 4;
                        out.data[o] = px[0];
                        out.data[o + 1] = px[1];
                        out.data[o + 2] = px[2];
                        out.data[o + 3] = px[3];
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn trim_transparent(&self, pad: usize) -> Self {
        let mut min_x = self.width;
        let mut min_y = self.height;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut found = false;

        for y in 0..self.height {
            for x in 0..self.width {
                if self.get(x, y)[3] > 0 {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                    found = true;
                }
            }
        }

        if !found {
            return Self::new(1 + pad * 2, 1 + pad * 2);
        }

        let cw = max_x - min_x + 1;
        let ch = max_y - min_y + 1;
        let nw = cw + pad * 2;
        let nh = ch + pad * 2;
        let mut out = Self::new(nw, nh);
        for y in 0..ch {
            for x in 0..cw {
                out.set(x + pad, y + pad, self.get(min_x + x, min_y + y));
            }
        }
        out
    }

    pub fn add_outline(&self, color: [u8; 4], eight_way: bool) -> Self {
        let mut out = self.clone();
        for y in 0..self.height {
            for x in 0..self.width {
                if self.get(x, y)[3] != 0 {
                    continue;
                }
                let mut touches = false;
                if x > 0 && self.get(x - 1, y)[3] > 0 {
                    touches = true;
                }
                if !touches && x + 1 < self.width && self.get(x + 1, y)[3] > 0 {
                    touches = true;
                }
                if !touches && y > 0 && self.get(x, y - 1)[3] > 0 {
                    touches = true;
                }
                if !touches && y + 1 < self.height && self.get(x, y + 1)[3] > 0 {
                    touches = true;
                }
                if eight_way && !touches {
                    if x > 0 && y > 0 && self.get(x - 1, y - 1)[3] > 0 {
                        touches = true;
                    }
                    if !touches && x + 1 < self.width && y > 0 && self.get(x + 1, y - 1)[3] > 0 {
                        touches = true;
                    }
                    if !touches && x > 0 && y + 1 < self.height && self.get(x - 1, y + 1)[3] > 0 {
                        touches = true;
                    }
                    if !touches
                        && x + 1 < self.width
                        && y + 1 < self.height
                        && self.get(x + 1, y + 1)[3] > 0
                    {
                        touches = true;
                    }
                }
                if touches {
                    out.set(x, y, color);
                }
            }
        }
        out
    }
}

#[inline]
pub fn pack_rgba(px: [u8; 4]) -> u32 {
    ((px[0] as u32) << 24) | ((px[1] as u32) << 16) | ((px[2] as u32) << 8) | (px[3] as u32)
}

#[inline]
pub fn unpack_rgba(v: u32) -> [u8; 4] {
    [
        ((v >> 24) & 0xFF) as u8,
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
    ]
}

#[inline]
pub fn rgb_dist_l1(a: [u8; 3], b: [u8; 3]) -> u32 {
    let dr = if a[0] >= b[0] { a[0] - b[0] } else { b[0] - a[0] } as u32;
    let dg = if a[1] >= b[1] { a[1] - b[1] } else { b[1] - a[1] } as u32;
    let db = if a[2] >= b[2] { a[2] - b[2] } else { b[2] - a[2] } as u32;
    dr + dg + db
}

pub fn parse_hex_color(s: &str) -> Result<[u8; 4], String> {
    let hex = if let Some(rest) = s.strip_prefix('#') {
        rest
    } else {
        s
    };
    let b = hex.as_bytes();
    if b.len() == 6 {
        let r = parse_hex_byte(b[0], b[1])?;
        let g = parse_hex_byte(b[2], b[3])?;
        let bl = parse_hex_byte(b[4], b[5])?;
        Ok([r, g, bl, 255])
    } else if b.len() == 8 {
        let r = parse_hex_byte(b[0], b[1])?;
        let g = parse_hex_byte(b[2], b[3])?;
        let bl = parse_hex_byte(b[4], b[5])?;
        let a = parse_hex_byte(b[6], b[7])?;
        Ok([r, g, bl, a])
    } else {
        Err(String::from("expected #RRGGBB or #RRGGBBAA hex color"))
    }
}

fn parse_hex_nibble(c: u8) -> Result<u8, String> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(String::from("invalid hex digit")),
    }
}

fn parse_hex_byte(hi: u8, lo: u8) -> Result<u8, String> {
    Ok((parse_hex_nibble(hi)? << 4) | parse_hex_nibble(lo)?)
}

pub fn push_hex_byte(out: &mut String, v: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push(HEX[(v >> 4) as usize] as char);
    out.push(HEX[(v & 0x0F) as usize] as char);
}

pub fn push_u64(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0usize;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    while len > 0 {
        len -= 1;
        out.push(buf[len] as char);
    }
}

pub fn push_fixed2(out: &mut String, hundredths: u64) {
    push_u64(out, hundredths / 100);
    out.push('.');
    let frac = hundredths % 100;
    out.push((b'0' + (frac / 10) as u8) as char);
    out.push((b'0' + (frac % 10) as u8) as char);
}
