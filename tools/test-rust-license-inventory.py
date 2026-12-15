# Dosya Yolu: REPO_ROOT/tools/test-rust-license-inventory.py
# Amac: Lisans envanteri checksum ve kimlik kontrollerini test eder
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Sentetik paket arsivi ile olumlu ve olumsuz fixture testleri
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location(
    "inventory", Path(__file__).with_name("collect-rust-license-inventory.py"))
inventory = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(inventory)


class InventoryTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.cache = self.root / "registry/cache/test"
        self.cache.mkdir(parents=True)
        self.lock = self.root / "Cargo.lock"
        self.archive = self.cache / "fixture-1.0.0.crate"

    def fixture(self, declaration='license = "MIT"\n', manifest_name="fixture",
                source=inventory.REGISTRY, checksum=None):
        with tarfile.open(self.archive, "w:gz") as tar:
            data = f'[package]\nname = "{manifest_name}"\nversion = "1.0.0"\n{declaration}'.encode()
            member = tarfile.TarInfo("fixture-1.0.0/Cargo.toml")
            member.size = len(data)
            tar.addfile(member, io.BytesIO(data))
            member = tarfile.TarInfo("fixture-1.0.0/LICENSE")
            data = b"synthetic fixture"
            member.size = len(data)
            tar.addfile(member, io.BytesIO(data))
        self.lock.write_text(
            f'[[package]]\nname = "fixture"\nversion = "1.0.0"\nsource = "{source}"\n'
            f'checksum = "{checksum or inventory.sha256(self.archive)}"\n', encoding="utf-8")

    def test_declaration(self):
        self.fixture()
        result = inventory.collect(self.lock, self.root)
        self.assertEqual(result["registry_package_count"], 1)
        self.assertEqual(result["packages"][0]["declared_license"], "MIT")
        self.assertEqual(result["license_review"], "NOT_RUN")

    def test_license_file(self):
        self.fixture('license-file = "LICENSE"\n')
        result = inventory.collect(self.lock, self.root)
        self.assertTrue(result["packages"][0]["license_file_present"])
        self.assertEqual(result["without_license_evidence"], 0)

    def test_missing_declaration(self):
        self.fixture("")
        self.assertEqual(inventory.collect(self.lock, self.root)["without_license_evidence"], 1)

    def test_checksum_mismatch(self):
        self.fixture(checksum="0" * 64)
        with self.assertRaisesRegex(ValueError, "Missing checksum-verified archive"):
            inventory.collect(self.lock, self.root)

    def test_wrong_identity(self):
        self.fixture(manifest_name="wrong")
        with self.assertRaisesRegex(ValueError, "Manifest identity mismatch"):
            inventory.collect(self.lock, self.root)

    def test_unsupported_registry(self):
        self.fixture(source="registry+https://example.invalid")
        with self.assertRaisesRegex(ValueError, "Unsupported locked package"):
            inventory.collect(self.lock, self.root)


if __name__ == "__main__":
    unittest.main()
