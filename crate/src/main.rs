// SPDX-License-Identifier: MIT
// spex: zero-dependency pixel art & sprite engine compiled with Anthropic Rattle (-O3).

mod audit;
mod cli;
mod crc;
mod gif;
mod img;
mod png;
mod render;
mod sheet;
mod snap;
mod svg;
#[path = "zlib_rattle.rs"]
mod zlib_codec;

fn collect_args() -> Vec<String> {
    let mut out = Vec::new();
    let mut raw = std::env::args();
    while let Some(bytes) = raw.next_bytes() {
        match String::from_utf8(bytes.to_vec()) {
            Ok(s) => out.push(s),
            Err(_) => out.push(String::new()),
        }
    }
    out
}

fn main() -> u8 {
    let args = collect_args();
    cli::run_cli(&args)
}
