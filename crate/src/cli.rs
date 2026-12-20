// SPDX-License-Identifier: MIT
// Command-line dispatcher for spex: snap/clean, audit, sheet, gif, svg, render.

use std::fs;
use std::io::{self, Read, Write};

use crate::audit::{audit_image, format_audit_json};
use crate::gif::{encode_gif, GifOptions};
use crate::img::{parse_hex_color, push_u64, RgbaImage};
use crate::png::{decode_png, encode_png};
use crate::render::{render_script, RenderOptions};
use crate::sheet::{assemble_sheet, format_sheet_meta_json, SheetOptions};
use crate::snap::{snap_clean, BgMode, SnapOptions};
use crate::svg::encode_svg;

const VERSION_STR: &str = "spex 0.1.0 (zero-dependency Rattle pixel & sprite engine)\n";

const HELP_STR: &str = "\
spex 0.1.0 - ultra-fast pixel art & sprite engine for AI agents

USAGE:
  spex <command> [options] [inputs...]

COMMANDS:
  snap, clean   Clean AI fake-pixel PNGs (auto pitch snap, mixel cleanup, hard alpha, bg key)
  audit         Output pixel-art QA JSON (pitch, blockPurityPct, mixelLeakPct, semiAlphaPx)
  sheet         Assemble multiple PNG frames into a sprite sheet PNG (+ optional JSON atlas)
  gif           Encode multiple PNG frames into a transparent looping GIF89a
  svg           Export a PNG sprite as greedy 2D RLE-merged crisp SVG
  render        Render a minimal ASCII/JSON pixel script to PNG, SVG, or animated GIF

OPTIONS (per command):
  snap/clean:   <in.png> -o <out.png> [--pitch auto|N] [--scale N] [--alpha-thresh 128]
                [--bg auto|#RRGGBB] [--bg-tol 48] [--trim] [--pad N] [--colors N] [--rgba] [--level 6]
  audit:        <in.png>... [--pitch N] [--strict]
  sheet:        <f1.png> <f2.png>... -o <sheet.png> [--cols N] [--pad N] [--scale N] [--meta atlas.json]
  gif:          <f1.png> <f2.png>... -o <out.gif> [--fps N | --delay CS] [--scale N] [--loop 0]
  svg:          <in.png> -o <out.svg> [--scale N]
  render:       <script.txt|script.json|-> -o <out.png|out.svg|out.gif> [--scale N]
                [--outline #RRGGBB] [--outline-8] [--pad N] [--remap k=#RRGGBB] [--fps N]

  -h, --help    Show this help
  -V, --version Show version
";

pub fn run_cli(args: &[String]) -> u8 {
    if args.len() < 2 {
        let _ = io::stdout().write_all(HELP_STR.as_bytes());
        return 0;
    }

    let cmd = args[1].as_str();
    let rest = &args[2..];

    let res = match cmd {
        "-h" | "--help" | "help" => {
            let _ = io::stdout().write_all(HELP_STR.as_bytes());
            Ok(())
        }
        "-V" | "--version" | "version" => {
            let _ = io::stdout().write_all(VERSION_STR.as_bytes());
            Ok(())
        }
        "snap" | "clean" => cmd_snap(rest),
        "audit" => cmd_audit(rest),
        "sheet" => cmd_sheet(rest),
        "gif" => cmd_gif(rest),
        "svg" => cmd_svg(rest),
        "render" => cmd_render(rest),
        _ => Err(format_err("unknown command: ", cmd)),
    };

    match res {
        Ok(()) => 0,
        Err(msg) => {
            let mut line = String::from("spex: error: ");
            line.push_str(&msg);
            line.push('\n');
            let _ = io::stderr().write_all(line.as_bytes());
            1
        }
    }
}

fn format_err(prefix: &str, val: &str) -> String {
    let mut s = String::from(prefix);
    s.push_str(val);
    s
}

fn parse_usize(s: &str, name: &str) -> Result<usize, String> {
    let mut acc = 0usize;
    let b = s.as_bytes();
    if b.is_empty() {
        return Err(format_err("invalid integer for ", name));
    }
    for &c in b {
        if c < b'0' || c > b'9' {
            return Err(format_err("invalid integer for ", name));
        }
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add((c - b'0') as usize))
            .ok_or_else(|| format_err("integer overflow for ", name))?;
    }
    Ok(acc)
}

fn read_input_bytes(path: &str) -> Result<Vec<u8>, String> {
    if path == "-" {
        let mut buf = Vec::new();
        io::stdin()
            .read_to_end(&mut buf)
            .map_err(|_| String::from("failed reading stdin"))?;
        Ok(buf)
    } else {
        fs::read(path).map_err(|_| format_err("cannot read file: ", path))
    }
}

fn write_output_bytes(path: &str, data: &[u8]) -> Result<(), String> {
    if path == "-" {
        io::stdout()
            .write_all(data)
            .map_err(|_| String::from("failed writing stdout"))
    } else {
        fs::write(path, data).map_err(|_| format_err("cannot write file: ", path))
    }
}

fn cmd_snap(args: &[String]) -> Result<(), String> {
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut opts = SnapOptions::default();
    let mut force_rgba = false;
    let mut level: u8 = 6;
    let mut print_json = false;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after -o"));
                }
                output = Some(args[i].clone());
            }
            "--pitch" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --pitch"));
                }
                if args[i] == "auto" {
                    opts.pitch = None;
                } else {
                    let p = parse_usize(&args[i], "--pitch")?;
                    if p == 0 {
                        return Err(String::from("--pitch must be >= 1"));
                    }
                    opts.pitch = Some(p);
                }
            }
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --scale"));
                }
                opts.scale = parse_usize(&args[i], "--scale")?;
            }
            "--alpha-thresh" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --alpha-thresh"));
                }
                let v = parse_usize(&args[i], "--alpha-thresh")?;
                opts.alpha_thresh = if v > 255 { 255 } else { v as u8 };
            }
            "--bg" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --bg"));
                }
                if args[i] == "auto" {
                    opts.bg = BgMode::Auto;
                } else if args[i] == "none" {
                    opts.bg = BgMode::None;
                } else {
                    let c = parse_hex_color(&args[i])?;
                    opts.bg = BgMode::Color([c[0], c[1], c[2]]);
                }
            }
            "--bg-tol" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --bg-tol"));
                }
                opts.bg_tol = parse_usize(&args[i], "--bg-tol")? as u32;
            }
            "--trim" => {
                opts.trim = true;
            }
            "--pad" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --pad"));
                }
                opts.pad = parse_usize(&args[i], "--pad")?;
            }
            "--colors" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --colors"));
                }
                opts.max_colors = Some(parse_usize(&args[i], "--colors")?);
            }
            "--rgba" => {
                force_rgba = true;
            }
            "--level" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --level"));
                }
                let lv = parse_usize(&args[i], "--level")?;
                level = if lv > 10 { 10 } else { lv as u8 };
            }
            "--json" => {
                print_json = true;
            }
            _ if a.starts_with('-') && a != "-" => {
                return Err(format_err("unknown snap option: ", a));
            }
            _ => {
                if input.is_none() {
                    input = Some(args[i].clone());
                } else if output.is_none() {
                    output = Some(args[i].clone());
                } else {
                    return Err(format_err("unexpected argument: ", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| String::from("snap requires an input PNG"))?;
    let out_path = output.ok_or_else(|| String::from("snap requires -o <out.png>"))?;

    let raw = read_input_bytes(&in_path)?;
    let img = decode_png(&raw)?;
    let res = snap_clean(&img, &opts)?;
    let encoded = encode_png(&res.image, level, force_rgba)?;
    write_output_bytes(&out_path, &encoded)?;

    if print_json {
        let mut s = String::with_capacity(200);
        s.push_str("{\"ok\":true,\"detectedPitchPx\":");
        push_u64(&mut s, res.detected_pitch as u64);
        s.push_str(",\"nativeGrid\":[");
        push_u64(&mut s, res.native_width as u64);
        s.push(',');
        push_u64(&mut s, res.native_height as u64);
        s.push_str("],\"outputSize\":[");
        push_u64(&mut s, res.image.width as u64);
        s.push(',');
        push_u64(&mut s, res.image.height as u64);
        s.push_str("],\"bytes\":");
        push_u64(&mut s, encoded.len() as u64);
        s.push_str("}\n");
        let _ = io::stdout().write_all(s.as_bytes());
    }
    Ok(())
}

fn cmd_audit(args: &[String]) -> Result<(), String> {
    let mut inputs: Vec<String> = Vec::new();
    let mut forced_pitch: Option<usize> = None;
    let mut strict = false;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--pitch" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --pitch"));
                }
                let p = parse_usize(&args[i], "--pitch")?;
                if p == 0 {
                    return Err(String::from("--pitch must be >= 1"));
                }
                forced_pitch = Some(p);
            }
            "--strict" => {
                strict = true;
            }
            _ if a.starts_with('-') && a != "-" => {
                return Err(format_err("unknown audit option: ", a));
            }
            _ => {
                inputs.push(args[i].clone());
            }
        }
        i += 1;
    }

    if inputs.is_empty() {
        return Err(String::from("audit requires at least one PNG input"));
    }

    let mut all_pass = true;
    for path in &inputs {
        let raw = read_input_bytes(path)?;
        let img = decode_png(&raw)?;
        let rep = audit_image(&img, forced_pitch);
        if !rep.pass {
            all_pass = false;
        }
        let line = format_audit_json(path, &rep, raw.len());
        io::stdout()
            .write_all(line.as_bytes())
            .map_err(|_| String::from("failed writing audit JSON"))?;
    }

    if strict && !all_pass {
        return Err(String::from("one or more sprites failed strict pixel audit"));
    }
    Ok(())
}

fn cmd_sheet(args: &[String]) -> Result<(), String> {
    let mut inputs: Vec<String> = Vec::new();
    let mut output: Option<String> = None;
    let mut meta_out: Option<String> = None;
    let mut opts = SheetOptions::default();
    let mut force_rgba = false;
    let mut level: u8 = 6;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after -o"));
                }
                output = Some(args[i].clone());
            }
            "--meta" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --meta"));
                }
                meta_out = Some(args[i].clone());
            }
            "--cols" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --cols"));
                }
                opts.cols = parse_usize(&args[i], "--cols")?;
            }
            "--pad" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --pad"));
                }
                opts.pad = parse_usize(&args[i], "--pad")?;
            }
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --scale"));
                }
                opts.scale = parse_usize(&args[i], "--scale")?;
            }
            "--rgba" => {
                force_rgba = true;
            }
            "--level" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --level"));
                }
                let lv = parse_usize(&args[i], "--level")?;
                level = if lv > 10 { 10 } else { lv as u8 };
            }
            _ if a.starts_with('-') => {
                return Err(format_err("unknown sheet option: ", a));
            }
            _ => inputs.push(args[i].clone()),
        }
        i += 1;
    }

    let out_path = output.ok_or_else(|| String::from("sheet requires -o <sheet.png>"))?;
    if inputs.is_empty() {
        return Err(String::from("sheet requires input PNG files"));
    }

    let mut frames: Vec<RgbaImage> = Vec::with_capacity(inputs.len());
    for path in &inputs {
        let raw = read_input_bytes(path)?;
        frames.push(decode_png(&raw)?);
    }

    let res = assemble_sheet(&frames, &opts)?;
    let encoded = encode_png(&res.image, level, force_rgba)?;
    write_output_bytes(&out_path, &encoded)?;

    if let Some(meta_path) = meta_out {
        let json = format_sheet_meta_json(&out_path, &inputs, &res);
        write_output_bytes(&meta_path, json.as_bytes())?;
    }
    Ok(())
}

fn cmd_gif(args: &[String]) -> Result<(), String> {
    let mut inputs: Vec<String> = Vec::new();
    let mut output: Option<String> = None;
    let mut opts = GifOptions::default();
    let mut scale: usize = 1;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after -o"));
                }
                output = Some(args[i].clone());
            }
            "--fps" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --fps"));
                }
                let fps = parse_usize(&args[i], "--fps")?;
                if fps == 0 {
                    return Err(String::from("--fps must be >= 1"));
                }
                let cs = (100 + fps / 2) / fps;
                opts.delay_cs = if cs < 2 { 2 } else { cs as u16 };
            }
            "--delay" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --delay"));
                }
                opts.delay_cs = parse_usize(&args[i], "--delay")? as u16;
            }
            "--loop" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --loop"));
                }
                opts.loop_count = parse_usize(&args[i], "--loop")? as u16;
            }
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --scale"));
                }
                scale = parse_usize(&args[i], "--scale")?;
            }
            _ if a.starts_with('-') => {
                return Err(format_err("unknown gif option: ", a));
            }
            _ => inputs.push(args[i].clone()),
        }
        i += 1;
    }

    let out_path = output.ok_or_else(|| String::from("gif requires -o <out.gif>"))?;
    if inputs.is_empty() {
        return Err(String::from("gif requires input PNG files"));
    }

    let mut frames: Vec<RgbaImage> = Vec::with_capacity(inputs.len());
    for path in &inputs {
        let raw = read_input_bytes(path)?;
        let img = decode_png(&raw)?;
        frames.push(img.scale_nearest(scale)?);
    }
    let refs: Vec<&RgbaImage> = frames.iter().collect();
    let gif_bytes = encode_gif(&refs, &opts)?;
    write_output_bytes(&out_path, &gif_bytes)
}

fn cmd_svg(args: &[String]) -> Result<(), String> {
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut scale: usize = 1;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after -o"));
                }
                output = Some(args[i].clone());
            }
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --scale"));
                }
                scale = parse_usize(&args[i], "--scale")?;
            }
            _ if a.starts_with('-') && a != "-" => {
                return Err(format_err("unknown svg option: ", a));
            }
            _ => {
                if input.is_none() {
                    input = Some(args[i].clone());
                } else if output.is_none() {
                    output = Some(args[i].clone());
                } else {
                    return Err(format_err("unexpected argument: ", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| String::from("svg requires an input PNG"))?;
    let out_path = output.ok_or_else(|| String::from("svg requires -o <out.svg>"))?;
    let raw = read_input_bytes(&in_path)?;
    let img = decode_png(&raw)?;
    let svg = encode_svg(&img, scale)?;
    write_output_bytes(&out_path, svg.as_bytes())
}

fn cmd_render(args: &[String]) -> Result<(), String> {
    let mut input: Option<String> = None;
    let mut output: Option<String> = None;
    let mut opts = RenderOptions::default();
    let mut gif_opts = GifOptions::default();
    let mut level: u8 = 6;
    let mut force_rgba = false;

    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after -o"));
                }
                output = Some(args[i].clone());
            }
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --scale"));
                }
                opts.scale = parse_usize(&args[i], "--scale")?;
            }
            "--outline" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --outline"));
                }
                opts.outline = Some(parse_hex_color(&args[i])?);
            }
            "--outline-8" => {
                opts.outline_8 = true;
            }
            "--pad" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --pad"));
                }
                opts.pad = parse_usize(&args[i], "--pad")?;
            }
            "--remap" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --remap"));
                }
                let spec = args[i].as_str();
                let eq = spec
                    .find('=')
                    .ok_or_else(|| String::from("--remap expects k=#RRGGBB"))?;
                let lhs = &spec[..eq];
                let rhs = &spec[eq + 1..];
                if lhs.len() != 1 {
                    return Err(String::from("--remap symbol must be 1 ASCII byte"));
                }
                let col = parse_hex_color(rhs)?;
                opts.remaps.push((lhs.as_bytes()[0], col));
            }
            "--fps" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --fps"));
                }
                let fps = parse_usize(&args[i], "--fps")?;
                if fps == 0 {
                    return Err(String::from("--fps must be >= 1"));
                }
                let cs = (100 + fps / 2) / fps;
                gif_opts.delay_cs = if cs < 2 { 2 } else { cs as u16 };
            }
            "--rgba" => {
                force_rgba = true;
            }
            "--level" => {
                i += 1;
                if i >= args.len() {
                    return Err(String::from("missing value after --level"));
                }
                let lv = parse_usize(&args[i], "--level")?;
                level = if lv > 10 { 10 } else { lv as u8 };
            }
            _ if a.starts_with('-') && a != "-" => {
                return Err(format_err("unknown render option: ", a));
            }
            _ => {
                if input.is_none() {
                    input = Some(args[i].clone());
                } else if output.is_none() {
                    output = Some(args[i].clone());
                } else {
                    return Err(format_err("unexpected argument: ", a));
                }
            }
        }
        i += 1;
    }

    let in_path = input.ok_or_else(|| String::from("render requires a script file or '-'"))?;
    let out_path = output.ok_or_else(|| String::from("render requires -o <out.png|out.svg|out.gif>"))?;

    let raw = read_input_bytes(&in_path)?;
    let text = String::from_utf8(raw).map_err(|_| String::from("script is not valid UTF-8"))?;
    let frames = render_script(&text, &opts)?;

    if out_path.ends_with(".svg") {
        let svg = encode_svg(&frames[0], 1)?;
        write_output_bytes(&out_path, svg.as_bytes())
    } else if out_path.ends_with(".gif") {
        let refs: Vec<&RgbaImage> = frames.iter().collect();
        let gif_bytes = encode_gif(&refs, &gif_opts)?;
        write_output_bytes(&out_path, &gif_bytes)
    } else {
        let img = if frames.len() == 1 {
            frames[0].clone()
        } else {
            assemble_sheet(&frames, &SheetOptions::default())?.image
        };
        let encoded = encode_png(&img, level, force_rgba)?;
        write_output_bytes(&out_path, &encoded)
    }
}
