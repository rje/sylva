#!/usr/bin/env python3
"""Gate 12: exports plants under their own name and under nonsense, and lists every file that differs by more than the name.
Usage: tools/names.py path/to/sylva species..."""
import pathlib, re, subprocess, sys, tempfile

NEW, NICE = "qx7_vobl", "Zug (Plim drofa)"
sylva, root, bad = sys.argv[1], pathlib.Path(__file__).parent.parent, 0
for name in sys.argv[2:]:
    text = (root / "recipes" / f"{name}.toml").read_text()
    nice = re.search(r'^display_name = "(.*)"', text, re.M)[1]
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        other = re.sub(r'^id = ".*"', f'id = "{NEW}"', text, count=1, flags=re.M)
        other = re.sub(r'^display_name = ".*"', f'display_name = "{NICE}"', other, count=1, flags=re.M)
        sides = []
        for stem, recipe in (("own", text), (NEW, other)):
            file, out = tmp / f"{name if stem == 'own' else NEW}.toml", tmp / stem
            file.write_text(recipe)
            done = subprocess.run([sylva, "build", file, "--tex-res", "256", "--gltf", "--out", out], capture_output=True, text=True)
            if done.returncode:
                sys.exit(done.stderr)
            files = {}
            for f in out.rglob("*"):
                if f.is_file():
                    data = f.read_bytes()
                    # On both sides, because a leaf or a colour may bear the plant's name as well. In any spelling.
                    for a, b in ((nice, NICE), (name, NEW)):
                        for form in (str, str.capitalize, str.title, lambda s: s.title().replace("_", "")):
                            data = data.replace(form(a).encode(), form(b).encode())
                    files[str(f.relative_to(out)).replace(name, NEW)] = data
            sides.append(files)
        odd = sorted(k for k in sides[0].keys() | sides[1].keys() if sides[0].get(k) != sides[1].get(k))
        bad += bool(odd)
        print(f"{name}: {len(sides[0])} files, " + (f"differ: {', '.join(odd)}" if odd else "the same but for the name"), flush=True)
sys.exit(bool(bad))
