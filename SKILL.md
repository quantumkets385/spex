---
name: spex
description: Ultra-fast, zero-dependency pixel art and sprite engine for AI coding agents. Use whenever cleaning AI-generated fake pixel art (pitch snap, mixel cleanup, background keying, hard alpha), auditing sprite pixel integrity, rendering sprites from compact ASCII/JSON scripts with 1px outlines, or assembling sprite sheets, transparent looping GIF89a animations, and RLE-merged crisp SVGs.
---

# spex: Pixel Art & Sprite Engine for AI Agents

`spex` is a single static Linux x86-64 ELF binary (`< 500 KiB`, zero runtime dependencies, zero Python/Pillow/ImageMagick setup) compiled with Anthropic Rattle (`-O3`, whole-program verified backend + formally proved `#![total]` zlib).

Use `spex` instead of writing throwaway Python/Pillow or ImageMagick shell scripts whenever you need deterministic, millisecond-latency pixel-art operations.

## Commands Quick Reference

| Task | Command |
|---|---|
| Audit PNG pixel quality (JSON) | `spex audit sprite.png [--pitch N] [--strict]` |
| Clean AI fake-pixel PNG to true pixel art | `spex clean raw.png -o clean.png --bg auto --trim --scale 2 --json` |
| Render ASCII/JSON script to PNG/SVG/GIF | `spex render hero.txt -o hero.png --outline '#0B1220' --scale 4` |
| Assemble multi-frame sprite sheet + atlas | `spex sheet f1.png f2.png ... -o sheet.png --cols 4 --meta atlas.json` |
| Encode transparent looping GIF89a | `spex gif f1.png f2.png ... -o anim.gif --fps 8 --scale 2` |
| Export minimal 2D-RLE crisp SVG | `spex svg sprite.png -o sprite.svg --scale 4` |

## 1. Clean AI-Generated Fake Pixel Art (`clean` / `snap`)

AI image generators output high-res PNGs with blurry grid boundaries, anti-aliased fringes, mixels, and solid green/magenta/black backgrounds. Run one command to recover crisp native pixel art:

```bash
spex clean raw_ai.png -o sprite.png \
  --bg auto --bg-tol 55 \
  --pitch auto \
  --alpha-thresh 128 \
  --trim --pad 2 \
  --scale 2 \
  --json
```

Key flags:
- `--bg auto | #RRGGBB | none`: Border flood-fill chroma key (`auto` detects median border RGB).
- `--bg-tol N`: Per-channel background tolerance (default `48`; use `55-70` for noisy AI green screens).
- `--pitch auto | N`: Auto-detects virtual pixel grid pitch (`1..32`) and phase offset, or locks to `N`.
- `--alpha-thresh N`: Hard alpha cutoff (default `128`), guaranteeing `semiAlphaPx == 0`.
- `--colors N`: Optional pure-integer palette quantization (`1..255` opaque colors).
- `--trim` / `--pad N`: Crop transparent bounds with optional integer pixel margin.
- `--scale N`: Integer `NEAREST` upscale (`1` = native 1x sprite).
- Outputs compact indexed `PLTE+tRNS` PNG automatically when `<= 256` colors (pass `--rgba` to force RGBA).

## 2. Pixel-Art Quality Gate (`audit`)

Emit deterministic JSON QA metrics for one or more PNGs (use `--strict` in CI/agent loops to exit non-zero on failure):

```bash
spex audit sprite.png --strict
```

Example output:
```json
{"file":"sprite.png","width":426,"height":320,"detectedPitchPx":2,"phaseOffset":[0,0],"nativeGrid":[213,160],"blockPurityPct":100.00,"mixelLeakPct":0.00,"semiAlphaPx":0,"opaquePx":76032,"transparentPx":60288,"paletteCount":64,"bytes":14210,"pass":true}
```

Pass criteria: `semiAlphaPx == 0`, `blockPurityPct >= 99.50`, `mixelLeakPct <= 0.50`.

## 3. Generate Sprites Directly from Compact Text (`render`)

Instead of invoking an external image model for icons, UI badges, tiles, or small characters, write a compact ASCII or JSON pixel script and render it in `< 2 ms` with automatic 1px outlines and palette swaps.

### ASCII format (supports multi-frame animations separated by `---`)
```text
# palette
. = transparent
c = #42C6E8
g = #F5B83D
w = #FFFFFF
# frame 1
..cc..
.cggc.
cgwwgc
.cggc.
..cc..
---
..cc..
.cwwc.
cwggwc
.cwwc.
..cc..
```

### JSON format
```json
{"palette":{"c":"#42C6E8","g":"#F5B83D","w":"#FFFFFF"},"grid":["..cc..",".cggc.","cgwwgc",".cggc.","..cc.."]}
```

Render targets (selected automatically by output extension):
- `-o sprite.png`: Single frame PNG (or horizontal sprite sheet if script has multiple frames).
- `-o sprite.gif --fps 8`: Transparent looping GIF89a with `disposal=2` (zero frame ghosting).
- `-o sprite.svg`: Greedy 2D RLE-merged crisp `<path>` SVG.
- Add `--outline '#0B1220'` (4-neighbor) or `--outline-8` (8-neighbor) for instant pixel-art silhouettes.
- Add `--remap 'c=#FF55AA'` (repeatable) to generate color/rarity variants without editing the script.
- Pass `-` as input path to pipe scripts directly from stdin.

## 4. Assemble Sprite Sheets & Transparent GIFs (`sheet`, `gif`, `svg`)

```bash
# Horizontal strip + game-engine JSON atlas
spex sheet idle_0.png idle_1.png idle_2.png idle_3.png \
  -o hero_idle_sheet.png --cols 4 --pad 1 --scale 2 --meta hero_idle.json

# Transparent looping preview GIF (8 fps, 2x nearest scale)
spex gif idle_0.png idle_1.png idle_2.png idle_3.png \
  -o hero_idle.gif --fps 8 --scale 2

# Minimal crisp SVG (greedy 2D rectangle RLE)
spex svg idle_0.png -o hero_idle.svg --scale 4
```

## Notes

- Target binary is Linux x86-64 static ELF (zero libc / zero dynamic libraries).
- All PNG compression/decompression uses Rattle's formally proved `#![total]` zlib (`examples/zlib/zip`).
