"""Plants icons with the wrong stroke among real ones and measures what Heft catches.

For each stroke in STROKES, 200 real Lucide icons stay at 2 px and 20 others are
redrawn at that stroke. Heft runs on the SVGs and on 24 px and 16 px PNG exports.
Usage: python bench/planted.py LUCIDE_ICON_DIR   (writes bench/planted.json)
"""
import json, pathlib, random, re, shutil, subprocess, sys, tempfile

root = pathlib.Path(__file__).resolve().parent.parent
heft = root / "target" / "release" / ("heft.exe" if sys.platform == "win32" else "heft")
src = sorted(pathlib.Path(sys.argv[1]).glob("*.svg"))
STROKES = [1.5, 1.75, 1.85, 2.15, 2.25, 2.5]
FORMATS = ["svg", "png24", "png16"]
random.seed(11)

subprocess.run(["cargo", "build", "--release", "--example", "rasterize"], cwd=root, check=True, capture_output=True)
raster = root / "target" / "release" / "examples" / ("rasterize.exe" if sys.platform == "win32" else "rasterize")

def run(folder):
    out = folder / "out.json"
    subprocess.run([heft, "--no-fail", "--json", out, folder / "icons"], check=True, capture_output=True)
    return json.loads(out.read_text())

results = []
for stroke in STROKES:
    pick = random.sample(src, 220)
    keep, plant = pick[:200], pick[200:]
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        (t / "svg").mkdir()
        for f in keep:
            shutil.copy(f, t / "svg" / f.name)
        for f in plant:
            s = re.sub(r'stroke-width="2"', f'stroke-width="{stroke}"', f.read_text(encoding="utf-8"), count=1)
            (t / "svg" / ("planted-" + f.name)).write_text(s, encoding="utf-8")
        for fmt in FORMATS:
            d = t / fmt
            if fmt == "svg":
                shutil.copytree(t / "svg", d / "icons")
            else:
                subprocess.run([raster, t / "svg", d / "icons", fmt[3:]], check=True)
            icons = run(d)["icons"]
            planted = [i for i in icons if i["name"].startswith("planted-")]
            real = [i for i in icons if not i["name"].startswith("planted-")]
            row = {
                "stroke": stroke, "format": fmt,
                "caught": sum(i["flag"] for i in planted), "planted": len(planted),
                "false_flags": sum(i["flag"] for i in real), "real": len(real),
            }
            results.append(row)
            print(row)

(root / "bench" / "planted.json").write_text(json.dumps(results, indent=1))
