#!/usr/bin/env python3
"""
Same-machine 3-way benchmark harness for spex vs Python (Pillow+NumPy) vs ImageMagick.

Every benchmark invokes the target executable directly (no shell wrapper) so
wall-clock latency and Maximum Resident Set Size (/usr/bin/time -v) reflect
true process startup, compute, and memory footprint.
"""

import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def run_timed(cmd, runs=10):
    times_ms = []
    rss_kib = []
    for _ in range(runs):
        t0 = time.perf_counter()
        proc = subprocess.run(
            ["/usr/bin/time", "-v"] + cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=True,
        )
        dt = (time.perf_counter() - t0) * 1000.0
        times_ms.append(dt)
        stderr_txt = proc.stderr.decode("utf-8", errors="replace")
        for line in stderr_txt.splitlines():
            if "Maximum resident set size" in line:
                rss_kib.append(int(line.split(":")[-1].strip()))
                break
    return {
        "runs": runs,
        "min_ms": round(min(times_ms), 3),
        "median_ms": round(statistics.median(times_ms), 3),
        "mean_ms": round(statistics.mean(times_ms), 3),
        "max_ms": round(max(times_ms), 3),
        "peak_rss_kib": max(rss_kib) if rss_kib else None,
        "median_rss_kib": int(statistics.median(rss_kib)) if rss_kib else None,
    }


def make_8_frames(native_png: Path, frames_dir: Path):
    """Create 8 deterministic bobbing animation frames from a real 320x320 native sprite."""
    from PIL import Image
    import numpy as np

    base = Image.open(native_png).convert("RGBA")
    arr = np.array(base)
    h, w, _ = arr.shape
    paths = []
    shifts = [0, -1, -2, -3, -2, -1, 0, 1]
    for idx, dy in enumerate(shifts):
        frame = np.zeros_like(arr)
        if dy < 0:
            frame[: h + dy, :, :] = arr[-dy:, :, :]
        elif dy > 0:
            frame[dy:, :, :] = arr[: h - dy, :, :]
        else:
            frame[:, :, :] = arr
        out_p = frames_dir / f"frame_{idx:02d}.png"
        Image.fromarray(frame, mode="RGBA").save(out_p)
        paths.append(str(out_p))
    return paths


PY_BENCH_SCRIPT = r'''
import json, sys
import numpy as np
from PIL import Image

mode = sys.argv[1]
if mode == "startup":
    print("ok")
elif mode == "audit":
    im = Image.open(sys.argv[2]).convert("RGBA")
    arr = np.array(im)
    h, w, _ = arr.shape
    a = arr[:, :, 3]
    semi = int(((a > 0) & (a < 255)).sum())
    opaque = int((a == 255).sum())
    col_e = np.abs(np.diff(arr.astype(np.int16), axis=1)).sum(axis=(0, 2))
    row_e = np.abs(np.diff(arr.astype(np.int16), axis=0)).sum(axis=(1, 2))
    tc, tr = int(col_e.sum()), int(row_e.sum())
    best_p, best_s = 1, 0.0
    for p in range(2, min(33, w // 4, h // 4)):
        sc = max(col_e[off::p].sum() for off in range(p)) / tc if tc else 0.0
        sr = max(row_e[off::p].sum() for off in range(p)) / tr if tr else 0.0
        exp = 1.0 / p
        avg = 0.5 * (sc + sr)
        if avg > exp:
            contrast = (avg - exp) / (1.0 - exp)
            if contrast >= 0.35 and (contrast > best_s + 0.02 or (best_p > 1 and p % best_p == 0 and contrast + 0.015 >= best_s)):
                best_s, best_p = contrast, p
    blocks = arr[: (h // best_p) * best_p, : (w // best_p) * best_p].reshape(h // best_p, best_p, w // best_p, best_p, 4)
    pure = np.all(blocks == blocks[:, 0:1, :, 0:1, :], axis=(1, 3, 4))
    purity = float(pure.mean() * 100.0)
    print(json.dumps({"w": w, "h": h, "pitch": best_p, "purity": round(purity, 2), "semi": semi, "opaque": opaque}))
elif mode == "clean":
    inp, outp = sys.argv[2], sys.argv[3]
    im = Image.open(inp).convert("RGBA")
    arr = np.array(im)
    h, w, _ = arr.shape
    border = np.concatenate([arr[:4, :, :3].reshape(-1, 3), arr[-4:, :, :3].reshape(-1, 3), arr[:, :4, :3].reshape(-1, 3), arr[:, -4:, :3].reshape(-1, 3)], axis=0)
    bg = np.median(border, axis=0).astype(np.int16)
    dist = np.abs(arr[:, :, :3].astype(np.int16) - bg).sum(axis=2)
    from collections import deque
    vis = np.zeros((h, w), dtype=bool)
    q = deque()
    for x in range(w):
        if dist[0, x] <= 165: vis[0, x] = True; q.append((0, x))
        if dist[h - 1, x] <= 165: vis[h - 1, x] = True; q.append((h - 1, x))
    for y in range(1, h - 1):
        if dist[y, 0] <= 165: vis[y, 0] = True; q.append((y, 0))
        if dist[y, w - 1] <= 165: vis[y, w - 1] = True; q.append((y, w - 1))
    while q:
        cy, cx = q.popleft()
        arr[cy, cx] = (0, 0, 0, 0)
        for ny, nx in ((cy-1,cx),(cy+1,cx),(cy,cx-1),(cy,cx+1)):
            if 0 <= ny < h and 0 <= nx < w and not vis[ny, nx] and dist[ny, nx] <= 165:
                vis[ny, nx] = True
                q.append((ny, nx))
    p = 4
    nh, nw = h // p, w // p
    core = arr[:nh*p, :nw*p].reshape(nh, p, nw, p, 4)[:, 1:3, :, 1:3, :]
    alpha_ok = (core[:, :, :, :, 3] >= 128).sum(axis=(1, 3)) >= 2
    med = np.median(core[:, :, :, :, :3], axis=(1, 3)).astype(np.uint8)
    out = np.zeros((nh, nw, 4), dtype=np.uint8)
    out[alpha_ok, :3] = med[alpha_ok]
    out[alpha_ok, 3] = 255
    ys, xs = np.where(out[:, :, 3] > 0)
    crop = out[ys.min():ys.max()+1, xs.min():xs.max()+1]
    padded = np.pad(crop, ((4, 4), (4, 4), (0, 0)))
    res = Image.fromarray(padded, mode="RGBA").resize((padded.shape[1]*2, padded.shape[0]*2), Image.NEAREST)
    res.save(outp)
elif mode == "sheet":
    sheet_out = sys.argv[2]
    frames = [Image.open(p).convert("RGBA") for p in sys.argv[3:]]
    w, h = frames[0].size
    sheet = Image.new("RGBA", (w * len(frames), h), (0, 0, 0, 0))
    for i, f in enumerate(frames):
        sheet.paste(f, (i * w, 0))
    sheet.save(sheet_out)
elif mode == "gif":
    gif_out = sys.argv[2]
    frames = [Image.open(p).convert("RGBA") for p in sys.argv[3:]]
    frames[0].save(gif_out, save_all=True, append_images=frames[1:], duration=120, loop=0, disposal=2)
elif mode == "render_png":
    script_path, png_out = sys.argv[2], sys.argv[3]
    pal = {".": (0, 0, 0, 0)}
    rows = []
    for line in open(script_path):
        s = line.strip()
        if not s or s.startswith("#"): continue
        if s == "---": break
        if "=" in s and len(s.split("=", 1)[0].strip()) == 1:
            k, v = s.split("=", 1)
            v = v.strip()
            if v == "transparent": pal[k.strip()] = (0,0,0,0)
            else:
                h = v.lstrip("#")
                pal[k.strip()] = (int(h[0:2],16), int(h[2:4],16), int(h[4:6],16), 255)
        else:
            rows.append(s)
    gh, gw = len(rows), max(len(r) for r in rows)
    arr = np.zeros((gh+2, gw+2, 4), dtype=np.uint8)
    for y, r in enumerate(rows):
        for x, ch in enumerate(r):
            arr[y+1, x+1] = pal[ch]
    out = arr.copy()
    a = arr[:, :, 3] > 0
    for y in range(gh+2):
        for x in range(gw+2):
            if not a[y, x]:
                if (x>0 and a[y,x-1]) or (x+1<gw+2 and a[y,x+1]) or (y>0 and a[y-1,x]) or (y+1<gh+2 and a[y+1,x]):
                    out[y, x] = (11, 18, 32, 255)
    im = Image.fromarray(out, mode="RGBA").resize(((gw+2)*4, (gh+2)*4), Image.NEAREST)
    im.save(png_out)
elif mode == "render_svg":
    script_path, svg_out = sys.argv[2], sys.argv[3]
    pal = {".": (0, 0, 0, 0)}
    rows = []
    for line in open(script_path):
        s = line.strip()
        if not s or s.startswith("#"): continue
        if s == "---": break
        if "=" in s and len(s.split("=", 1)[0].strip()) == 1:
            k, v = s.split("=", 1)
            v = v.strip()
            if v == "transparent": pal[k.strip()] = (0,0,0,0)
            else:
                h = v.lstrip("#")
                pal[k.strip()] = (int(h[0:2],16), int(h[2:4],16), int(h[4:6],16), 255)
        else:
            rows.append(s)
    gh, gw = len(rows), max(len(r) for r in rows)
    arr = np.zeros((gh+2, gw+2, 4), dtype=np.uint8)
    for y, r in enumerate(rows):
        for x, ch in enumerate(r):
            arr[y+1, x+1] = pal[ch]
    out = arr.copy()
    a = arr[:, :, 3] > 0
    for y in range(gh+2):
        for x in range(gw+2):
            if not a[y, x]:
                if (x>0 and a[y,x-1]) or (x+1<gw+2 and a[y,x+1]) or (y>0 and a[y-1,x]) or (y+1<gh+2 and a[y+1,x]):
                    out[y, x] = (11, 18, 32, 255)
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {gw+2} {gh+2}" shape-rendering="crispEdges">']
    for y in range(gh+2):
        for x in range(gw+2):
            r,g,b,al = out[y, x]
            if al > 0:
                parts.append(f'<rect x="{x}" y="{y}" width="1" height="1" fill="#{r:02X}{g:02X}{b:02X}"/>')
    parts.append("</svg>\n")
    open(svg_out, "w").write("".join(parts))
'''


def main():
    if len(sys.argv) < 5:
        print("Usage: run_bench.py <spex_bin> <clean_640.png> <native_320.png> <raw_1024.png> [out_json]")
        sys.exit(2)

    spex_bin = os.path.abspath(sys.argv[1])
    clean_640 = os.path.abspath(sys.argv[2])
    native_320 = os.path.abspath(sys.argv[3])
    raw_1024 = os.path.abspath(sys.argv[4])
    out_json = sys.argv[5] if len(sys.argv) > 5 else "benchmark_raw.json"

    im_bin = shutil.which("magick") or shutil.which("convert")
    py_bin = shutil.which("python3")

    with tempfile.TemporaryDirectory(prefix="spex_bench_") as tmp:
        tmp_p = Path(tmp)
        py_helper = tmp_p / "py_bench.py"
        py_helper.write_text(PY_BENCH_SCRIPT)

        frames_dir = tmp_p / "frames"
        frames_dir.mkdir()
        frames = make_8_frames(Path(native_320), frames_dir)

        script_txt = tmp_p / "hero.txt"
        script_txt.write_text(
            "# palette\n"
            ". = transparent\n"
            "c = #42C6E8\n"
            "g = #F5B83D\n"
            "w = #FFFFFF\n"
            "d = #1C3A5E\n"
            "# grid\n"
            "....cccc....\n"
            "..ccddddcc..\n"
            ".cddggggddc.\n"
            "cdggwwwwggdc\n"
            "cdggwwwwggdc\n"
            ".cddggggddc.\n"
            "..ccddddcc..\n"
            "....cccc....\n"
        )

        # Warmup once
        subprocess.run([spex_bin, "--version"], stdout=subprocess.DEVNULL, check=True)
        subprocess.run([py_bin, str(py_helper), "startup"], stdout=subprocess.DEVNULL, check=True)

        cpu_model = ""
        try:
            for line in open("/proc/cpuinfo"):
                if line.startswith("model name"):
                    cpu_model = line.split(":", 1)[1].strip()
                    break
        except Exception:
            pass

        results = {
            "meta": {
                "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                "platform": platform.platform(),
                "machine": platform.machine(),
                "cpu_model": cpu_model,
                "spex_bytes": os.path.getsize(spex_bin),
                "python": subprocess.check_output([py_bin, "--version"]).decode().strip(),
                "imagemagick": subprocess.check_output([im_bin, "--version"]).decode().splitlines()[0] if im_bin else None,
            },
            "tasks": {},
        }

        # Task A: Cold startup
        results["tasks"]["startup"] = {
            "spex": run_timed([spex_bin, "--version"], runs=15),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "startup"], runs=15),
        }
        if im_bin:
            results["tasks"]["startup"]["imagemagick"] = run_timed([im_bin, "--version"], runs=15)

        # Task B: Audit 640x640 RGBA sprite
        results["tasks"]["audit_640"] = {
            "spex": run_timed([spex_bin, "audit", clean_640], runs=10),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "audit", clean_640], runs=10),
        }

        # Task C: Clean 1024x1024 raw AI green-screen mixel PNG -> 2x true pixel PNG
        spex_clean_out = str(tmp_p / "spex_clean.png")
        py_clean_out = str(tmp_p / "py_clean.png")
        results["tasks"]["clean_raw_1024"] = {
            "spex": run_timed([spex_bin, "clean", raw_1024, "-o", spex_clean_out, "--bg", "auto", "--bg-tol", "55", "--trim", "--pad", "4", "--scale", "2"], runs=7),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "clean", raw_1024, py_clean_out], runs=7),
        }
        if im_bin:
            im_clean_out = str(tmp_p / "im_clean.png")
            results["tasks"]["clean_raw_1024"]["imagemagick"] = run_timed(
                [im_bin, raw_1024, "-fuzz", "22%", "-fill", "none", "-draw", "color 0,0 floodfill", "-filter", "Point", "-resize", "25%", "-trim", "+repage", "-bordercolor", "none", "-border", "4", "-filter", "Point", "-resize", "200%", im_clean_out],
                runs=7,
            )

        # Task D1: Assemble 8-frame 320x320 sprite sheet PNG
        spex_sheet = str(tmp_p / "spex_sheet.png")
        py_sheet = str(tmp_p / "py_sheet.png")
        results["tasks"]["sheet_8x320"] = {
            "spex": run_timed([spex_bin, "sheet"] + frames + ["-o", spex_sheet], runs=7),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "sheet", py_sheet] + frames, runs=7),
        }
        if im_bin:
            im_sheet = str(tmp_p / "im_sheet.png")
            results["tasks"]["sheet_8x320"]["imagemagick"] = run_timed([im_bin] + frames + ["+append", im_sheet], runs=7)

        # Task D2: Encode 8-frame 320x320 transparent looping GIF89a
        spex_gif = str(tmp_p / "spex_anim.gif")
        py_gif = str(tmp_p / "py_anim.gif")
        results["tasks"]["gif_8x320"] = {
            "spex": run_timed([spex_bin, "gif"] + frames + ["-o", spex_gif, "--fps", "8"], runs=7),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "gif", py_gif] + frames, runs=7),
        }
        if im_bin:
            im_gif = str(tmp_p / "im_anim.gif")
            results["tasks"]["gif_8x320"]["imagemagick"] = run_timed(
                [im_bin, "-dispose", "Background", "-delay", "12", "-loop", "0"] + frames + [im_gif],
                runs=7,
            )

        # Task E1: Render ASCII pixel script + 1px outline -> PNG
        spex_r_png = str(tmp_p / "spex_r.png")
        py_r_png = str(tmp_p / "py_r.png")
        results["tasks"]["render_outline_png"] = {
            "spex": run_timed([spex_bin, "render", str(script_txt), "-o", spex_r_png, "--outline", "#0B1220", "--scale", "4"], runs=15),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "render_png", str(script_txt), py_r_png], runs=15),
        }

        # Task E2: Render ASCII pixel script + 1px outline -> RLE SVG
        spex_r_svg = str(tmp_p / "spex_r.svg")
        py_r_svg = str(tmp_p / "py_r.svg")
        results["tasks"]["render_outline_svg"] = {
            "spex": run_timed([spex_bin, "render", str(script_txt), "-o", spex_r_svg, "--outline", "#0B1220", "--scale", "4"], runs=15),
            "python_pillow_numpy": run_timed([py_bin, str(py_helper), "render_svg", str(script_txt), py_r_svg], runs=15),
        }

        # Verify 0-diff outputs with Pillow
        from PIL import Image
        sh_s = Image.open(spex_sheet).convert("RGBA")
        sh_p = Image.open(py_sheet).convert("RGBA")
        rn_s = Image.open(spex_r_png).convert("RGBA")
        rn_p = Image.open(py_r_png).convert("RGBA")
        gif_s = Image.open(spex_gif)
        results["verification"] = {
            "sheet_exact_pixel_match_vs_pillow": (sh_s.size == sh_p.size and sh_s.tobytes() == sh_p.tobytes()),
            "render_png_exact_pixel_match_vs_pillow": (rn_s.size == rn_p.size and rn_s.tobytes() == rn_p.tobytes()),
            "spex_gif_frames": getattr(gif_s, "n_frames", 1),
            "spex_gif_bytes": os.path.getsize(spex_gif),
            "py_gif_bytes": os.path.getsize(py_gif),
            "spex_svg_bytes": os.path.getsize(spex_r_svg),
            "py_svg_bytes": os.path.getsize(py_r_svg),
            "spex_clean_bytes": os.path.getsize(spex_clean_out),
            "py_clean_bytes": os.path.getsize(py_clean_out),
            "spex_sheet_bytes": os.path.getsize(spex_sheet),
            "py_sheet_bytes": os.path.getsize(py_sheet),
        }

    Path(out_json).write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
