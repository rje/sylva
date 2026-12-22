"""Builds a plant through the Python module. Run: python3 test_bindings.py <built library>"""

import hashlib
import importlib.util
import pathlib
import shutil
import sys
import tempfile
import unittest

LIBRARY = pathlib.Path(sys.argv.pop())


def load(folder):
    target = pathlib.Path(folder) / "sylva_py.so"
    shutil.copy(LIBRARY, target)
    spec = importlib.util.spec_from_file_location("sylva_py", target)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def digest(folder):
    files = sorted(p for p in pathlib.Path(folder).rglob("*") if p.is_file())
    return {str(p.relative_to(folder)): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}


class Bindings(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.tmp.cleanup)
        cls.sylva = load(cls.tmp.name)

    def build(self, name, **options):
        out = pathlib.Path(self.tmp.name) / name
        return out, self.sylva.generate_with_stats("meadow_grass", str(out), tex_res=128, **options)

    def test_lists_species(self):
        self.assertIn("english_oak", str(self.sylva.list_species()))

    def test_exports_a_plant(self):
        out, stats = self.build("a")
        self.assertTrue(pathlib.Path(stats["root_usda"]).is_file())
        self.assertEqual(stats["species"], "meadow_grass")
        self.assertGreater(stats["triangles"], 0)
        self.assertGreater(stats["height_m"], 0)

    def test_same_seed_same_files_and_other_seed_differs(self):
        a, b, c = (self.build(n, seed=s)[0] for n, s in (("s1", 5), ("s2", 5), ("s3", 6)))
        self.assertEqual(digest(a), digest(b))
        self.assertNotEqual(digest(a), digest(c))

    def test_rejects_bad_input(self):
        for bad in ({"tex_res": 100}, {"season": "monsoon"}, {"age": 9.0}):
            with self.assertRaises(ValueError):
                self.sylva.generate("meadow_grass", self.tmp.name + "/bad", **bad)
        with self.assertRaises(ValueError):
            self.sylva.generate("no_such_plant", self.tmp.name + "/bad")


if __name__ == "__main__":
    unittest.main()
