"""Makes the small copies of the scanned surfaces that the web page fetches: python3 tools/surfaces/small.py"""
import pathlib
from PIL import Image

FOLDER = pathlib.Path(__file__).resolve().parents[2] / "crates/sylva-mesh/surfaces"
(FOLDER / "small").mkdir(exist_ok=True)
for file in sorted(FOLDER.glob("*.jpg")):
    # Slopes are numbers, not colours: they keep all of their colour channels' pixels.
    Image.open(file).resize((512, 512), Image.LANCZOS).save(FOLDER / "small" / file.name, quality=82, subsampling=0 if "normal" in file.name else 2, optimize=True)
