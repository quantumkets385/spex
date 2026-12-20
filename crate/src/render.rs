// SPDX-License-Identifier: MIT
// Ultra-minimal ASCII and JSON pixel-script renderer for AI agents.
// Supports palette definitions, palette remaps, multi-frame scripts (separated by `---`),
// automatic 1px 4-way or 8-way silhouette outlining, padding, and integer scaling.

use crate::img::{parse_hex_color, RgbaImage};

#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub scale: usize,
    pub outline: Option<[u8; 4]>,
    pub outline_8: bool,
    pub pad: usize,
    pub remaps: Vec<(u8, [u8; 4])>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            scale: 1,
            outline: None,
            outline_8: false,
            pad: 0,
            remaps: Vec::new(),
        }
    }
}

pub fn render_script(text: &str, opts: &RenderOptions) -> Result<Vec<RgbaImage>, String> {
    if opts.scale == 0 {
        return Err(String::from("scale must be >= 1"));
    }
    let trimmed = text.trim();
    let (mut palette, raw_frames) = if trimmed.starts_with('{') {
        parse_json_script(trimmed)?
    } else {
        parse_ascii_script(trimmed)?
    };

    // Apply CLI palette remaps.
    for &(sym, color) in &opts.remaps {
        palette[sym as usize] = Some(color);
    }

    if raw_frames.is_empty() {
        return Err(String::from("pixel script contains no grid rows"));
    }

    let mut out_frames = Vec::with_capacity(raw_frames.len());
    for grid in &raw_frames {
        let h = grid.len();
        let mut w = 0usize;
        for row in grid {
            if row.len() > w {
                w = row.len();
            }
        }
        if w == 0 || h == 0 {
            return Err(String::from("empty frame grid in pixel script"));
        }

        // Reserve 1px border automatically if outline is requested so silhouette never clips.
        let extra = opts.pad + if opts.outline.is_some() { 1 } else { 0 };
        let cw = w + extra * 2;
        let ch = h + extra * 2;
        let mut img = RgbaImage::new(cw, ch);

        for (y, row) in grid.iter().enumerate() {
            let bytes = row.as_bytes();
            for (x, &ch_byte) in bytes.iter().enumerate() {
                if ch_byte == b'.' || ch_byte == b' ' {
                    continue;
                }
                let px = match palette[ch_byte as usize] {
                    Some(c) => c,
                    None => {
                        return Err(format_unknown_symbol(ch_byte));
                    }
                };
                img.set(x + extra, y + extra, px);
            }
        }

        if let Some(oc) = opts.outline {
            img = img.add_outline(oc, opts.outline_8);
        }

        let scaled = img.scale_nearest(opts.scale)?;
        out_frames.push(scaled);
    }

    Ok(out_frames)
}

fn format_unknown_symbol(b: u8) -> String {
    let mut s = String::from("undefined palette symbol: '");
    if b >= 32 && b < 127 {
        s.push(b as char);
    } else {
        s.push('?');
    }
    s.push('\'');
    s
}

fn parse_ascii_script(text: &str) -> Result<([Option<[u8; 4]>; 256], Vec<Vec<String>>), String> {
    let mut palette: [Option<[u8; 4]>; 256] = [None; 256];
    palette[b'.' as usize] = Some([0, 0, 0, 0]);
    palette[b'_' as usize] = Some([0, 0, 0, 0]);

    let mut frames: Vec<Vec<String>> = Vec::new();
    let mut cur_frame: Vec<String> = Vec::new();
    let mut in_grid = false;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('#') || line.starts_with("//") {
            let lower = line.to_ascii_lowercase();
            if lower.contains("grid") || lower.contains("frame") {
                in_grid = true;
            } else if lower.contains("palette") {
                in_grid = false;
            }
            continue;
        }
        if line == "---" {
            if !cur_frame.is_empty() {
                frames.push(cur_frame);
                cur_frame = Vec::new();
            }
            in_grid = true;
            continue;
        }

        // Check palette entry syntax: `<char> = <#hex | transparent | none>`
        if !in_grid {
            if let Some((sym, col)) = try_parse_palette_line(line)? {
                palette[sym as usize] = Some(col);
                continue;
            }
        } else if let Some((sym, col)) = try_parse_palette_line(line)? {
            // Also allow palette declarations before/between grids if `x = #hex`.
            palette[sym as usize] = Some(col);
            continue;
        }

        in_grid = true;
        cur_frame.push(String::from(line));
    }

    if !cur_frame.is_empty() {
        frames.push(cur_frame);
    }

    Ok((palette, frames))
}

fn try_parse_palette_line(line: &str) -> Result<Option<(u8, [u8; 4])>, String> {
    let eq_pos = match line.find('=') {
        Some(p) => p,
        None => return Ok(None),
    };
    let lhs = line[..eq_pos].trim();
    let rhs = line[eq_pos + 1..].trim();
    if lhs.len() != 1 {
        return Ok(None);
    }
    let sym = lhs.as_bytes()[0];
    let col = parse_color_token(rhs)?;
    Ok(Some((sym, col)))
}

fn parse_color_token(tok: &str) -> Result<[u8; 4], String> {
    let t = tok.trim();
    if t.eq_ignore_ascii_case("transparent") || t.eq_ignore_ascii_case("none") || t == "." {
        return Ok([0, 0, 0, 0]);
    }
    parse_hex_color(t)
}

/// Minimal zero-dependency JSON parser for sprite scripts:
/// `{ "palette": { "k": "#0B1220", ".": "transparent" }, "grid": ["..kk..", ...] }`
/// or `{ "palette": {...}, "frames": [ ["..."], ["..."] ] }`
fn parse_json_script(text: &str) -> Result<([Option<[u8; 4]>; 256], Vec<Vec<String>>), String> {
    let mut palette: [Option<[u8; 4]>; 256] = [None; 256];
    palette[b'.' as usize] = Some([0, 0, 0, 0]);
    let mut frames: Vec<Vec<String>> = Vec::new();

    let mut cur = JsonCursor::new(text.as_bytes());
    cur.skip_ws();
    cur.expect(b'{')?;
    loop {
        cur.skip_ws();
        if cur.peek() == Some(b'}') {
            break;
        }
        let key = cur.parse_string()?;
        cur.skip_ws();
        cur.expect(b':')?;
        cur.skip_ws();

        if key == "palette" {
            cur.expect(b'{')?;
            loop {
                cur.skip_ws();
                if cur.peek() == Some(b'}') {
                    cur.pos += 1;
                    break;
                }
                let pk = cur.parse_string()?;
                cur.skip_ws();
                cur.expect(b':')?;
                cur.skip_ws();
                let pv = cur.parse_string()?;
                if pk.len() == 1 {
                    palette[pk.as_bytes()[0] as usize] = Some(parse_color_token(&pv)?);
                }
                cur.skip_ws();
                if cur.peek() == Some(b',') {
                    cur.pos += 1;
                } else {
                    cur.expect(b'}')?;
                    break;
                }
            }
        } else if key == "grid" {
            let rows = cur.parse_string_array()?;
            frames.push(rows);
        } else if key == "frames" {
            cur.expect(b'[')?;
            loop {
                cur.skip_ws();
                if cur.peek() == Some(b']') {
                    cur.pos += 1;
                    break;
                }
                let rows = cur.parse_string_array()?;
                frames.push(rows);
                cur.skip_ws();
                if cur.peek() == Some(b',') {
                    cur.pos += 1;
                } else {
                    cur.expect(b']')?;
                    break;
                }
            }
        } else {
            cur.skip_value()?;
        }

        cur.skip_ws();
        if cur.peek() == Some(b',') {
            cur.pos += 1;
        } else {
            cur.expect(b'}')?;
            break;
        }
    }

    Ok((palette, frames))
}

struct JsonCursor<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        if self.pos < self.b.len() {
            Some(self.b[self.pos])
        } else {
            None
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.b.len() {
            match self.b[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn expect(&mut self, ch: u8) -> Result<(), String> {
        if self.peek() == Some(ch) {
            self.pos += 1;
            Ok(())
        } else {
            Err(String::from("malformed JSON sprite script"))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut s = String::new();
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            self.pos += 1;
            if c == b'"' {
                return Ok(s);
            }
            if c == b'\\' {
                if self.pos >= self.b.len() {
                    return Err(String::from("unterminated JSON escape"));
                }
                let esc = self.b[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    other => s.push(other as char),
                }
            } else {
                s.push(c as char);
            }
        }
        Err(String::from("unterminated JSON string"))
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>, String> {
        self.expect(b'[')?;
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                break;
            }
            out.push(self.parse_string()?);
            self.skip_ws();
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else {
                self.expect(b']')?;
                break;
            }
        }
        Ok(out)
    }

    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => {
                let _ = self.parse_string()?;
                Ok(())
            }
            Some(b'{') => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        self.pos += 1;
                        return Ok(());
                    }
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    self.expect(b':')?;
                    self.skip_value()?;
                    self.skip_ws();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else {
                        self.expect(b'}')?;
                        return Ok(());
                    }
                }
            }
            Some(b'[') => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        self.pos += 1;
                        return Ok(());
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else {
                        self.expect(b']')?;
                        return Ok(());
                    }
                }
            }
            Some(_) => {
                while let Some(c) = self.peek() {
                    if c == b',' || c == b'}' || c == b']' || c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
                        break;
                    }
                    self.pos += 1;
                }
                Ok(())
            }
            None => Err(String::from("unexpected EOF in JSON")),
        }
    }
}
