# Dosya Yolu: REPO_ROOT/tools/test-target-dependency-evidence.py
# Amac: Hedef cozumleme grafi dev ve build sinirlarini dogrular
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Sentetik Cargo metadata fixture
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location(
    "target", Path(__file__).with_name("collect-target-dependency-evidence.py"))
target = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(target)


class TargetTests(unittest.TestCase):
    def test_build_and_dev_edges(self):
        def package(name, source="registry"):
            return {"id": name, "name": name, "version": "1.0.0", "source": source}

        def edge(name, kind):
            return {"pkg": name, "dep_kinds": [{"kind": kind}]}

        metadata = {
            "packages": [package("root", None), package("normal"), package("build"),
                         package("dev"), package("other")],
            "workspace_members": ["root"],
            "resolve": {"nodes": [{"id": "root", "deps": [edge("normal", None),
                                                           edge("build", "build"), edge("dev", "dev")]}]
                        + [{"id": name, "deps": []} for name in ("normal", "build", "dev", "other")]},
        }
        self.assertEqual(target.reachable(metadata, "root"),
                         {("normal", "1.0.0"), ("build", "1.0.0")})
        self.assertEqual(target.reachable(metadata, "root", True),
                         {("normal", "1.0.0"), ("build", "1.0.0"), ("dev", "1.0.0")})

    def test_missing_root(self):
        with self.assertRaisesRegex(ValueError, "one workspace root"):
            target.reachable({"packages": [], "workspace_members": [], "resolve": {"nodes": []}}, "root")


if __name__ == "__main__":
    unittest.main()
