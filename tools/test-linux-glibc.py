# Dosya Yolu: REPO_ROOT/tools/test-linux-glibc.py
# Amac: GLIBC ABI denetim kontratini test eder
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Version needs, negatif surum ve gercek ELF kontrolleri
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
from pathlib import Path
import shutil
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("abi", Path(__file__).with_name("check-linux-glibc.py"))
abi = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(abi)


class GlibcTests(unittest.TestCase):
    def test_only_needs_not_definitions(self):
        text = "Version definition section x\n Name: GLIBC_2.43\nVersion needs section y\n Name: GLIBC_2.39\n Name: GLIBCXX_3.4\n"
        self.assertEqual(abi.needs(text), ["GLIBC_2.39"])

    def test_numeric_versions(self):
        self.assertEqual(abi.violations(["GLIBC_2.9", "GLIBC_2.39", "GLIBC_2.43"], (2, 39)), ["GLIBC_2.43"])

    def test_unknown_and_relr(self):
        self.assertEqual(abi.violations(["GLIBC_PRIVATE", "GLIBC_ABI_DT_RELR"], (2, 39)), ["GLIBC_PRIVATE"])
        self.assertEqual(abi.violations(["GLIBC_ABI_DT_RELR"], (2, 35)), ["GLIBC_ABI_DT_RELR"])

    def test_real_elf(self):
        executable = Path(shutil.which("true")).resolve(strict=True)
        record = abi.inspect(executable, "true", (2, 39))
        self.assertTrue(record["glibc_needs"])
        self.assertEqual(record["sha256"], abi.digest(executable))
        self.assertTrue(abi.inspect(executable, "true", (1, 0))["violations"])

    def test_non_elf(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "text"
            path.write_text("fixture")
            self.assertIsNone(abi.inspect(path, "text", (2, 39)))

    def test_package_mismatch(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            package = root / "fixture.deb"
            package.write_bytes(b"fixture")
            with self.assertRaisesRegex(ValueError, "Package inventory mismatch"):
                abi.scan(package, root, {"package": {}}, "deb", (2, 39))


if __name__ == "__main__":
    unittest.main()
