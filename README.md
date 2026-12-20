# spex

**Built with [Anthropic's Rattle](https://github.com/anthropics/rattle)** (verified whole-program `-O3` + proved `#![total]` `zlib`), **`spex`** is a single `468.1 KiB` zero-dependency pixel-art and 2D sprite engine built for any AI coding agent and 2D game pipeline.

[![Built with Anthropic's Rattle](https://img.shields.io/badge/Built_with-Anthropic%27s_Rattle-D97757?style=for-the-badge)](https://github.com/anthropics/rattle)
[![Static Binary 468 KiB](https://img.shields.io/badge/Static_Binary-468_KiB-111827?style=for-the-badge)](https://github.com/quantumkets385/spex/releases/tag/v0.1.0)
[![Up to 114x Faster](https://img.shields.io/badge/Speed-Up_to_114x_Faster-EA580C?style=for-the-badge)](#same-machine-benchmarks-intel-xeon-ice-lake-260-ghz-ubuntu-2404-x86-64)
[![License: MIT](https://img.shields.io/badge/License-MIT-16A34A?style=for-the-badge)](./LICENSE)
[![Ships with SKILL.md](https://img.shields.io/badge/AI_Agent-Ships_with_SKILL.md-2563EB?style=for-the-badge)](./SKILL.md)

> Live demos, benchmarks, and v2 roadmap updates drop first on X at [@quantum_ket](https://x.com/quantum_ket).

![spex 4-in-1 pixel pipeline demo](media/spex-bob-splitscreen-14s.gif)

### Why Rattle? (`spex` vs Legacy Stacks in 3 Seconds)

Same-machine Intel Xeon Ice Lake benchmarks (`/usr/bin/time -v`, zero wrappers, [raw JSON](./bench/benchmark_raw.json)):

| Workload | `spex` ([Rattle](https://github.com/anthropics/rattle) `-O3`) | Legacy Tool (`Python` / `ImageMagick`) | Speedup / Savings |
|---|---:|---:|---:|
| **Runtime Footprint** | **`468 KiB`** (1 static ELF) | `34.2 MiB+` (`Python` + `Pillow` + `NumPy`) | **`> 70x` smaller** |
| **Cold Startup** | **`1.14 ms`** (`264 KiB` RAM) | `129.9 ms` (`39.0 MiB` RAM) | **`114x` faster** |
| **Text -> 1px-Outlined PNG** | **`1.45 ms`** (`848 KiB` RAM) | `139.2 ms` (`40.3 MiB` RAM) | **`96x` faster** |
| **Clean `1024x1024` Raw AI Art** | **`58.6 ms`** (`22.6 MiB` RAM) | `1,778 ms` (`64.6 MiB` RAM) | **`30.3x` faster** |
| **8-Frame Transparent GIF RAM** | **`5.2 MiB`** (`87.2 ms`) | `151.5 MiB` (`645.7 ms`, `ImageMagick`) | **`29.1x` less RAM** |
| **Full 6-Step Pipeline** | **`0.20 s`** (`204.2 ms`) | `2.62 s` (`2,620.5 ms`, `Python`) | **`12.8x` faster** |

## Visual Examples (3-Second Overview)

### 1. Clean Raw AI Art -> Crisp Transparent Sprite (`spex clean`)

Auto-detects the virtual pixel grid, flood-fill keys solid AI backgrounds (`#FF00FF` / green screen), snaps blurry mixels to hard pixels (`semiAlphaPx = 0`, `blockPurityPct = 100%`), trims, and exports integer-scaled PNGs in `58.6 ms` (`30.3x` faster than Python + Pillow + NumPy).

| Raw AI Input (`#FF00FF`, mixels) | `spex clean` Output (100% transparent, 0 mixels) |
| :---: | :---: |
| ![Raw AI sprite input](media/examples/raw_before.png) | ![spex clean transparent output](media/examples/clean_after.png) |

```bash
spex clean raw_ai.png -o clean.png --bg auto --bg-tol 55 --trim --scale 2 --json
```

### 2. One-Command Palette Skin Swaps (`--remap`)

Generate crisp faction, rarity, or elemental recolors directly on the native pixel grid with zero anti-aliasing bleed (`100%` block purity, `0` semi-transparent edge pixels).

| Azure (Base) | Crimson | Paladin |
| :---: | :---: | :---: |
| ![Azure knight skin](media/examples/skin_azure.png) | ![Crimson knight skin](media/examples/skin_crimson.png) | ![Paladin knight skin](media/examples/skin_paladin.png) |

### 3. Plain Text -> 1px-Outlined Game HUD Icons (`spex render --outline`)

Instead of calling an image model for small RPG HUD icons, write a few lines of ASCII and render crisp PNGs (`1.45 ms`) or greedy 2D-RLE SVGs (`1.27 ms`, `828 B`, `6.5x` smaller than per-pixel SVG) with automatic 1px outlines.

```text
# palette
. = transparent   w = #FFF5F7   h = #FF7A93   r = #EF233C   d = #9E122B
# icon_heart.txt (rendered via: spex render icon_heart.txt -o icon_heart.png --outline '#111318' --scale 10)
...rrr....rrr...
..rhhrr..rhhrr..
.rhwwhrrhrrrddr.
.rhrrrrrrrrrddr.
..rrrrrrrrrddd..
....rrrrrddd....
.......dd.......
```

| Heart (`333 B` PNG) | Mana Potion (`345 B` PNG) | Gem (`336 B` PNG) |
| :---: | :---: | :---: |
| ![Heart HUD icon](media/examples/icon_heart.png) | ![Mana potion HUD icon](media/examples/icon_potion.png) | ![Gold gem HUD icon](media/examples/icon_gem.png) |

### 4. Animated Transparent GIF & Game Engine Atlas (`spex gif` + `spex sheet --meta`)

Pack frames into a transparent looping `GIF89a` (`NETSCAPE2.0`, `disposal=2`, `87.2 ms` / `5.2 MiB` RSS vs `645.7 ms` / `151.5 MiB` ImageMagick) and a sprite sheet with game-engine JSON coordinates.

<table>
  <thead>
    <tr>
      <th align="center"><code>spex gif</code> Output (<code>256x256</code>, 8 fps, transparent loop)</th>
      <th align="left"><code>spex sheet --meta atlas.json</code></th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="middle">
        <img src="media/examples/knight_8f.gif" width="256" alt="Animated 8-frame knight GIF">
      </td>
      <td valign="middle">
<pre><code>{
  "image": "knight_8f_sheet_native_1x.png",
  "width": 1024, "height": 128,
  "frameWidth": 128, "frameHeight": 128,
  "cols": 8, "rows": 1,
  "frames": [
    {"index": 0, "x": 0,   "y": 0, "w": 128, "h": 128},
    {"index": 1, "x": 128, "y": 0, "w": 128, "h": 128},
    {"index": 7, "x": 896, "y": 0, "w": 128, "h": 128}
  ]
}</code></pre>
      </td>
    </tr>
  </tbody>
</table>

## Vision & What v1 Ships Today

AI coding agents shouldn't have to spin up `Python + Pillow + NumPy` (`~34.2 MiB` of packages) or `ImageMagick` just to clean a sprite, render an icon, or pack an animation, burning `130-1,780 ms` and `38-151 MiB` of RAM on every tool call.

Our goal with `spex` is a lightweight native toolkit that lets **any AI coding agent** create, clean, animate, and ship pixel graphics in milliseconds with zero runtime dependencies.

**v1 ships six core tools in one `468.1 KiB` binary + [`SKILL.md`](./SKILL.md):**

- **`spex clean` / `spex snap`**: Turns raw AI-generated images into crisp, transparent pixel sprites. Auto-detects virtual pixel pitch (`1..32`), keys solid backgrounds via border flood-fill, removes mixels, enforces hard alpha (`semiAlphaPx == 0`), trims, quantizes, and outputs integer-scaled PNGs (`PLTE+tRNS` when `<= 256` colors).
- **`spex render`**: Generates 1px-outlined pixel icons, UI badges, tiles, or multi-color character skins from compact text or JSON scripts (`--outline`, `--remap`), exporting PNG, crisp SVG, or looping GIF89a.
- **`spex sheet`**: Packs multi-frame PNG animations into horizontal strips or grids alongside game-ready JSON atlas metadata.
- **`spex gif`**: Pure-integer transparent looping GIF89a encoder (`NETSCAPE2.0`, `disposal=2`, variable-width LZW, automatic 5-5-5 quantization above 255 colors).
- **`spex svg`**: Minimal crisp `<path>` SVG exporter using greedy 2D rectangle RLE merging (`shape-rendering="crispEdges"`).
- **`spex audit`**: Outputs deterministic JSON pixel quality metrics (`detectedPitchPx`, `nativeGrid`, `blockPurityPct`, `mixelLeakPct`, `semiAlphaPx`, `paletteCount`, `pass`) with `--strict` exit codes for automated agent loops and CI.

## 10-Second Setup for Any AI Coding Agent

1. Download the prebuilt `468.1 KiB` static Linux x86-64 ELF from [Release `v0.1.0`](https://github.com/quantumkets385/spex/releases/tag/v0.1.0) (SHA-256 `822b44259030e3ef446c870866bf552be07f537f4f893b18fc438328ab7d61ae`), place it on `PATH`, and drop [`SKILL.md`](./SKILL.md) into your AI coding agent's skills directory:

```bash
curl -fsSL https://github.com/quantumkets385/spex/releases/download/v0.1.0/spex-linux-x86_64.stripped -o spex
chmod +x spex && sudo mv spex /usr/local/bin/spex
# Copy ./SKILL.md into your AI coding agent's skills folder
```

2. Ask your agent directly:

```text
Use spex to clean raw_character.png into a transparent 2x pixel sprite, generate 3 color skin variants, pack an 8-frame sprite sheet with atlas JSON, and export a transparent looping GIF at 8 fps.
```

### Direct CLI Examples

```bash
# 1. Audit any sprite PNG (strict JSON QA for CI / agent loops)
spex audit sprite.png --strict

# 2. Clean a raw 1024x1024 AI sprite into true 2x pixel art
spex clean raw_ai.png -o clean.png \
  --bg auto --bg-tol 55 --trim --pad 4 --scale 2 --json

# 3. Assemble 8 frames into a sprite sheet + atlas + transparent looping GIF
spex sheet f0.png f1.png f2.png f3.png f4.png f5.png f6.png f7.png \
  -o sheet.png --meta atlas.json
spex gif f0.png f1.png f2.png f3.png f4.png f5.png f6.png f7.png \
  -o anim.gif --fps 8

# 4. Render a sprite directly from compact text with 1px outline & color remap
spex render hero.txt -o hero.png --outline '#111318' --scale 4
spex render hero.txt -o hero_alt.png --outline '#111318' --remap 'c=#F5B83D' --scale 4
spex render hero.txt -o hero.svg --outline '#111318' --scale 4
```

## Same-Machine Benchmarks (Intel Xeon Ice Lake 2.60 GHz, Ubuntu 24.04 x86-64)

![spex same-machine benchmarks](media/spex-bench-hero-card.png)

Every command below was measured directly via `/usr/bin/time -v` (no shell wrappers) on the exact same machine using real production sprites (`1024x1024` raw AI mixel PNG, `640x640` RGBA sprite, and an 8-frame `320x320` RGBA animation set). Full raw JSON: [`bench/benchmark_raw.json`](./bench/benchmark_raw.json).

| Task (Median Latency / Peak RSS) | `spex` (Rattle `-O3` Verified) | Python 3.12 + Pillow + NumPy | ImageMagick 6.9 Q16 | Speedup vs Python / IM |
|---|---:|---:|---:|---:|
| **Binary / Runtime Footprint** | **`468.1 KiB`** (static, 0 deps) | `~34.2 MiB` pkgs (`PIL` + `numpy` + stdlib) | `~7.2 MiB` core + shared libs | **> 70x smaller** |
| **Cold Startup (`--version`)** | **`1.14 ms`** (`264 KiB` RSS) | `129.91 ms` (`38,976 KiB` RSS) | `5.01 ms` (`10,860 KiB` RSS) | **`114.0x` / `4.4x`** |
| **Render + 1px Outline -> PNG** | **`1.45 ms`** (`848 KiB` RSS) | `139.22 ms` (`40,272 KiB` RSS) | N/A | **`96.0x`** (`0-diff` match) |
| **Render + 1px Outline -> Crisp SVG** | **`1.27 ms`** (`464 KiB` RSS, `828 B`) | `129.40 ms` (`39,100 KiB` RSS, `5,396 B`) | N/A | **`102.2x`** (`6.5x` smaller SVG) |
| **Audit `640x640` Sprite (JSON QA)** | **`16.55 ms`** (`5,584 KiB` RSS) | `171.90 ms` (`51,432 KiB` RSS) | N/A | **`10.4x`** (`9.2x` less RAM) |
| **Clean `1024x1024` Raw AI Mixel PNG -> 2x** | **`58.63 ms`** (`22,608 KiB` RSS) | `1,778.32 ms` (`64,584 KiB` RSS) | `80.17 ms` (`37,404 KiB` RSS) | **`30.3x` / `1.37x`** |
| **Assemble 8x `320x320` Sprite Sheet PNG** | **`39.07 ms`** (`11,984 KiB` RSS) | `193.31 ms` (`46,528 KiB` RSS) | `83.94 ms` (`24,336 KiB` RSS) | **`4.95x` / `2.15x`** (`0-diff` match) |
| **Encode 8x `320x320` Transparent Looping GIF** | **`87.23 ms`** (`5,200 KiB` RSS) | `208.37 ms` (`46,908 KiB` RSS) | `645.67 ms` (`151,456 KiB` RSS) | **`2.39x` / `7.40x`** (`29.1x` less RAM vs IM) |
| **6-Step End-to-End Pipeline Sum** | **`204.2 ms`** (`0.20 s`) | `2,620.5 ms` (`2.62 s`) | N/A | **`12.8x` faster** |

## Building from Source with Rattle

1. Bootstrap `anthropics/rattle` at commit `3237c14` on Linux x86-64 with AVX2 (`./bootstrap.sh` produced byte-identical Stage 4 and Stage 5 `build/rattle` with SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0` in `3h 23m 42s` on 12 vCPU Intel Ice Lake).
2. Copy `crate/` to `rattle/spex/` inside the bootstrapped checkout and grant `visibility = ["//visibility:public"]` on `//examples/zlib/zip`.
3. Build the verified `-O3` whole-program static ELF:

```bash
cd rattle/rattle
bazel build --define=variant=faster //spex:spex
strip -s bazel-bin/spex/spex -o spex
```

## Roadmap (v2 & Beyond)

We are expanding `spex` into a complete zero-dependency 2D pixel asset toolkit for any AI coding agent. Candidate v2 modules:

- **Tilemap slicing & auto-tiling** (grid slicing, deduplication, and tileset metadata export)
- **Palette dithering & indexed color ramps** (Bayer / ordered dithering and retro palette presets)
- **Aseprite (`.ase` / `.aseprite`) import & export** (multi-layer and tagged frame interoperability)
- **Multi-platform prebuilt binaries** (broader platform support alongside Linux x86-64 static ELF)

Have a specific workflow or feature you want in v2? **Open a GitHub issue** to vote on priorities, or follow live demos and build notes on X at [@quantum_ket](https://x.com/quantum_ket).

## More Open-Source Tools from This Lab

- [`rattle-sha256sum`](https://github.com/quantumkets385/rattle-sha256sum): `113.3 KiB` zero-dependency SHA-256 CLI compiled on Rattle's verified `-O3` backend (`264 KiB` peak RSS, `1.11 ms` cold start, `247.4 MiB/s` pure scalar).
- [`btc-pq-antt`](https://github.com/quantumkets385/btc-pq-antt): Minimal AnTT formal proofs reproducing a real multi-key Bitcoin wallet state flaw adopted into BIP-363 (`bitcoin/bips#2407`).

## Notes & Verification

- **Rattle verification**: Compiled end-to-end through Rattle's verified whole-program `-O3` backend (`Checking the theorem of //spex:spex` and `Checking the verdict of //spex:spex` both passed). Memory and bounds safety verified across all 11 pure-integer modules (`zero unsafe`, `zero FFI`, `zero libc`), linking PNG deflate/inflate directly to Rattle's `#![total]` proved `//examples/zlib/zip` (`crate/proofs/Lib.antt`). See [`verification_evidence.txt`](./verification_evidence.txt).
- **Output parity**: `sheet_exact_pixel_match_vs_pillow: true` (`0` diffs across 8x `320x320` frames), `render_png_exact_pixel_match_vs_pillow: true` (`0` diffs), valid `GIF89a` verified by Pillow and CoreGraphics.
- **Status notice**: Built with Anthropic Rattle (`3237c14`), an experimental, unmaintained research preview with known soundness holes. Shipped under the MIT License for developer workflows, pixel-art pipelines, and reproducible benchmarks. `spex` does not replace Aseprite for interactive hand-drawing; it gives headless AI coding agents and CI pipelines a zero-install, MIT-licensed sub-500 KiB CLI.

## License

MIT
