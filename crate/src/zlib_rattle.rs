// SPDX-License-Identifier: MIT
// Adapter to Rattle's formally verified #![total] zlib crate (//examples/zlib/zip).

pub fn zlib_compress(data: &[u8], level: u8) -> Result<Vec<u8>, String> {
    let bound = zip::compress_bound(data.len());
    let mut out = vec![0u8; bound];
    let lvl = if level > 10 { 10 } else { level };
    let n = zip::compress(data, lvl, &mut out);
    out.truncate(n);
    Ok(out)
}

pub fn zlib_decompress(stream: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; expected_len];
    match zip::decompress(stream, &mut out) {
        Ok(n) => {
            out.truncate(n);
            Ok(out)
        }
        Err(_) => Err(String::from("zlib decompression failed")),
    }
}
