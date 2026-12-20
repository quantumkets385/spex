# spex

Ultra-fast, zero-dependency pixel art and sprite engine for AI coding agents and 2D game pipelines, compiled to a single static Linux x86-64 ELF (`468.1 KiB` stripped) with [Anthropic Rattle](https://github.com/anthropics/rattle) (`-O3`, `whole_program = True`, verified backend + `#![total]` proved `zlib`).

![spex 4-in-1 pixel pipeline demo](media/spex-bob-splitscreen-14s.gif)

> **Status notice**: Built with Anthropic Rattle (`3237c14`), an experimental, unmaintained research preview with known soundness holes. Shipped under the MIT License for developer workflows, pixel-art pipelines, and reproducible benchmarks.

## Why spex?

When an AI coding agent (Claude Code, Cursor, Codex, Antigravity) cleans AI-generated fake pixel art, runs a pixel QA check, renders a quick icon, or builds a sprite sheet + transparent looping GIF, it normally spins up `Python + Pillow + NumPy` or `ImageMagick`, burning `130 ms-1,780 ms` and `38-151 MiB` RAM on every call.

`spex` replaces that entire stack with **one `468.1 KiB` static binary** and one [`SKILL.md`](./SKILL.md):

- **`spex clean` / `spex snap`**: Auto-detects virtual pixel pitch (`1..32`), keys solid backgrounds via border flood-fill, removes mixels via center-zone mode/medoid voting, enforces hard alpha (`semiAlphaPx == 0`), trims, optionally quantizes, and exports crisp integer-scaled PNGs (auto-indexed `PLTE+tRNS` when `<= 256` colors).
- **`spex audit`**: Outputs deterministic JSON pixel-art QA metrics (`detectedPitchPx`, `nativeGrid`, `blockPurityPct`, `mixelLeakPct`, `semiAlphaPx`, `paletteCount`, `pass`) with `--strict` CI exit codes.
- **`spex render`**: Turns compact ASCII or JSON pixel scripts into PNGs, greedy 2D-RLE crisp SVGs, or transparent looping GIF89a animations with automatic 1px outlines (`--outline`) and palette remaps (`--remap`).
- **`spex sheet`**: Packs N PNG frames into horizontal strips or grids + game-engine JSON atlas metadata.
- **`spex gif`**: Pure-integer transparent looping GIF89a encoder (`NETSCAPE2.0`, `disposal=2`, variable-width LZW, automatic 5-5-5 quantization when `> 255` colors).
- **`spex svg`**: Greedy 2D rectangle RLE-merged `<path>` SVG exporter (`shape-rendering="crispEdges"`).

## Same-Machine Benchmarks (Intel Xeon Ice Lake 2.60 GHz, Ubuntu 24.04 x86-64)

![spex same-machine benchmarks](media/spex-bench-hero-card.png)

Every command below was measured directly via `/usr/bin/time -v` (no shell wrappers) on the exact same machine using real production sprites (`1024x1024` raw AI green-screen mixel PNG, `640x640` RGBA sprite, and an 8-frame `320x320` RGBA animation set). Full raw JSON: [`bench/benchmark_raw.json`](./bench/benchmark_raw.json).

| Task (Median Latency / Peak RSS) | `spex` (Rattle `-O3` Verified) | Python 3.12 + Pillow + NumPy | ImageMagick 6.9 Q16 | Speedup vs Python / IM |
|---|---:|---:|---:|---:|
| **Binary / Runtime Footprint** | **`468.1 KiB`** (static, 0 deps) | `~34.2 MiB` pkgs (`PIL` + `numpy` + stdlib) | `~7.2 MiB` core + shared libs | **> 70x smaller** |
| **Cold Startup (`--version`)** | **`1.14 ms`** (`264 KiB` RSS) | `129.91 ms` (`38,976 KiB` RSS) | `5.01 ms` (`10,860 KiB` RSS) | **`114.0x` / `4.4x`** |
| **Render + 1px Outline → PNG** | **`1.45 ms`** (`848 KiB` RSS) | `139.22 ms` (`40,272 KiB` RSS) | N/A | **`96.0x`** (`0-diff` match) |
| **Render + 1px Outline → Crisp SVG** | **`1.27 ms`** (`464 KiB` RSS, `828 B`) | `129.40 ms` (`39,100 KiB` RSS, `5,396 B`) | N/A | **`102.2x`** (`6.5x` smaller SVG) |
| **Audit `640x640` Sprite (JSON QA)** | **`16.55 ms`** (`5,584 KiB` RSS) | `171.90 ms` (`51,432 KiB` RSS) | N/A | **`10.4x`** (`9.2x` less RAM) |
| **Clean `1024x1024` Raw AI Mixel PNG → 2x** | **`58.63 ms`** (`22,608 KiB` RSS) | `1,778.32 ms` (`64,584 KiB` RSS) | `80.17 ms` (`37,404 KiB` RSS) | **`30.3x` / `1.37x`** |
| **Assemble 8×`320x320` Sprite Sheet PNG** | **`39.07 ms`** (`11,984 KiB` RSS) | `193.31 ms` (`46,528 KiB` RSS) | `83.94 ms` (`24,336 KiB` RSS) | **`4.95x` / `2.15x`** (`0-diff` match) |
| **Encode 8×`320x320` Transparent Looping GIF** | **`87.23 ms`** (`5,200 KiB` RSS) | `208.37 ms` (`46,908 KiB` RSS) | `645.67 ms` (`151,456 KiB` RSS) | **`2.39x` / `7.40x`** (`29.1x` less RAM vs IM) |
| **6-Step End-to-End Pipeline Sum** | **`204.2 ms`** (`0.20 s`) | `2,620.5 ms` (`2.62 s`) | N/A | **`12.8x` faster** |

**Aseprite CLI reference note**: Aseprite is proprietary/source-available desktop software (not redistributed inside headless Linux agent sandboxes without a license/Skia build, typically ~40–60 MB install footprint and ~80–200 ms CLI cold start). `spex` does not replace Aseprite for interactive hand-drawing; it gives headless AI coding agents and CI pipelines a zero-install, MIT-licensed sub-500 KiB CLI for automated pixel cleaning, auditing, script rendering, sprite sheets, SVGs, and GIFs.

**Output correctness**:
- `sheet_exact_pixel_match_vs_pillow: true` (`0` pixel diffs across all 8 × `320x320` frames)
- `render_png_exact_pixel_match_vs_pillow: true` (`0` pixel diffs)
- `spex_gif_frames: 8` (valid `GIF89a` with `NETSCAPE2.0` loop and `disposal=2`, verified by Pillow and CoreGraphics)
- `spex_svg_bytes: 828` vs naive per-pixel `5,396 B` (`6.5x` smaller via greedy 2D rectangle RLE)

## What Is Verified by Rattle

- Compiled end-to-end through Rattle's verified whole-program `-O3` backend (`Checking the theorem of //spex:spex` and `Checking the verdict of //spex:spex` both passed).
- Memory safety and bounds safety across all 11 pure-integer modules (`zero unsafe`, `zero FFI`, `zero libc`).
- PNG deflate/inflate links directly to Rattle's `#![total]` formally proved `//examples/zlib/zip` crate, with precondition proofs discharged in `crate/proofs/Lib.antt`.

## Quick Start (Linux x86-64)

Download the prebuilt static ELF from [Release `v0.1.0`](https://github.com/quantumkets385/spex/releases/tag/v0.1.0) (SHA-256 `822b44259030e3ef446c870866bf552be07f537f4f893b18fc438328ab7d61ae`):

```bash
curl -fsSL https://github.com/quantumkets385/spex/releases/download/v0.1.0/spex-linux-x86_64.stripped -o spex
chmod +x spex

# 1. Audit any sprite PNG
./spex audit sprite.png --strict

# 2. Clean a raw 1024x1024 AI green-screen pixel image into true 2x pixel art
./spex clean raw_ai.png -o clean.png \
  --bg auto --bg-tol 55 --trim --pad 4 --scale 2 --json

# 3. Assemble 8 frames into a sprite sheet + atlas + transparent looping GIF
./spex sheet f0.png f1.png f2.png f3.png f4.png f5.png f6.png f7.png \
  -o sheet.png --meta atlas.json
./spex gif f0.png f1.png f2.png f3.png f4.png f5.png f6.png f7.png \
  -o anim.gif --fps 8

# 4. Render a sprite directly from compact text with 1px outline
./spex render hero.txt -o hero.png --outline '#0B1220' --scale 4
./spex render hero.txt -o hero.svg --outline '#0B1220' --scale 4
```

## AI Agent Integration

Copy [`SKILL.md`](./SKILL.md) into your agent's skills directory and place `spex` on `PATH`.

## Building from Source with Rattle

1. Bootstrap `anthropics/rattle` at commit `3237c14` on Linux x86-64 with AVX2 (`./bootstrap.sh` produced byte-identical Stage 4 and Stage 5 `build/rattle` with SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0` in `3h 23m 42s` on 12 vCPU Intel Ice Lake).
2. Copy `crate/` to `rattle/spex/` inside the bootstrapped checkout and grant `visibility = ["//visibility:public"]` on `//examples/zlib/zip`.
3. Build the verified `-O3` whole-program static ELF:

```bash
cd rattle/rattle
bazel build --define=variant=faster //spex:spex
strip -s bazel-bin/spex/spex -o spex
```

## License

MIT
