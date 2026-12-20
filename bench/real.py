"""Runs Heft on whole real icon sets, and on real mixes of two sets.

Usage: python bench/real.py ICONS_SRC   (folder holding the unpacked npm packages)
Writes bench/real.json and the demo report docs/index.html.
"""
import json, pathlib, random, shutil, subprocess, sys, tempfile, time

root = pathlib.Path(__file__).resolve().parent.parent
heft = root / "target" / "release" / ("heft.exe" if sys.platform == "win32" else "heft")
src = pathlib.Path(sys.argv[1])
sets = {
    "Lucide": next(src.glob("lucide-static-*/package/icons")),
    "Tabler outline": next(src.glob("tabler-icons-*/package/icons/outline")),
    "Heroicons outline": next(src.glob("heroicons-*/package/24/outline")),
    "Phosphor regular": next(src.glob("phosphor-icons-core-*/package/assets/regular")),
}
random.seed(11)

def heft_on(folder, html=None):
    out = folder / "out.json"
    args = [heft, "--no-fail", "--json", out, folder]
    if html:
        args += ["--html", html]
    t = time.time()
    subprocess.run(args, check=True, capture_output=True)
    return json.loads(out.read_text()), time.time() - t

results = []
for name, d in sets.items():
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        shutil.copytree(d, t / "i")
        data, secs = heft_on(t / "i")
    icons = data["icons"]
    results.append({"run": name, "kind": "whole set", "icons": len(icons), "median": data["median"],
                     "flagged": sum(i["flag"] for i in icons), "seconds": round(secs, 1),
                     "top_flags": [i["name"] for i in sorted(icons, key=lambda i: -abs(i["rel"])) if i["flag"]][:8]})
    print(results[-1])

def mix(base, extra, n_extra, label, html=None):
    with tempfile.TemporaryDirectory() as t:
        i = pathlib.Path(t) / "i"
        i.mkdir()
        for f in random.sample(sorted(sets[base].glob("*.svg")), 200):
            shutil.copy(f, i / f.name)
        for f in random.sample(sorted(sets[extra].glob("*.svg")), n_extra):
            shutil.copy(f, i / ("from-" + extra.split()[0].lower() + "-" + f.name))
        if html:
            # Scripted, labeled: one Lucide icon redrawn at 1.75 px, the kind of slip a hand edit makes.
            f = sets[base] / "bell.svg"
            (i / "foreign-bell-1.75px.svg").write_text(f.read_text(encoding="utf-8").replace('stroke-width="2"', 'stroke-width="1.75"', 1), encoding="utf-8")
        data, _ = heft_on(i, html)
    icons = data["icons"]
    mixed = [x for x in icons if x["name"].startswith(("from-", "foreign-"))]
    own = [x for x in icons if not x["name"].startswith(("from-", "foreign-"))]
    results.append({"run": label, "kind": "real mix", "icons": len(icons), "median": data["median"],
                    "caught": sum(x["flag"] for x in mixed), "mixed_in": len(mixed),
                    "false_flags": sum(x["flag"] for x in own), "own": len(own)})
    print(results[-1])

mix("Lucide", "Heroicons outline", 12, "200 Lucide + 12 Heroicons")
mix("Lucide", "Phosphor regular", 12, "200 Lucide + 12 Phosphor")
mix("Lucide", "Tabler outline", 12, "200 Lucide + 12 Tabler")
mix("Heroicons outline", "Lucide", 12, "200 Heroicons + 12 Lucide")
(root / "docs").mkdir(exist_ok=True)
mix("Lucide", "Heroicons outline", 6, "demo: 200 Lucide + 6 Heroicons + 1 scripted", root / "docs" / "index.html")
(root / "bench" / "real.json").write_text(json.dumps(results, indent=1))
