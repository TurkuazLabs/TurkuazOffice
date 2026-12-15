# Dosya Yolu: REPO_ROOT/tools/test-distribution-inventory.py
# Amac: Paket envanteri butunluk ve kapsam sinirlarini test eder
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Sentetik dosya ve arsiv fixture testleri
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "inventory", Path(__file__).with_name("collect-distribution-inventory.py"))
inventory = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(inventory)


class DistributionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.scan = self.root / "scan"
        self.scan.mkdir()
        self.payload = self.scan / "turkuaz-office-desktop.exe"
        self.payload.write_bytes(b"fixture")
        self.lock = self.root / "Cargo.lock"
        self.lock.write_text("fixture", encoding="utf-8")
        self.sbom = self.root / "bom.json"
        self.sbom.write_text(json.dumps({"bomFormat": "CycloneDX", "components": []}))
        self.package = self.root / "fixture.tzpkg"

    def native_fixture(self, payload=b"fixture", extra=False):
        with zipfile.ZipFile(self.package, "w") as archive:
            archive.writestr("turkuaz-package.json", "{}")
            archive.writestr("payload/turkuaz-office-desktop.exe", payload)
            if extra:
                archive.writestr("unexpected.txt", "fixture")

    def test_empty_catalog_not_full_coverage(self):
        report = inventory.collect(self.payload, self.scan, self.sbom, [self.lock])
        self.assertEqual(report["sbom"]["component_count"], 0)
        self.assertEqual(report["static_linkage_coverage"], "UNKNOWN")
        self.assertEqual(report["scan_files"][0]["sha256"], inventory.digest(self.payload))
        self.assertFalse(report["production_approved"])

    def test_invalid_bom(self):
        self.sbom.write_text("{}")
        with self.assertRaises(ValueError):
            inventory.collect(self.payload, self.scan, self.sbom, [self.lock])

    def test_native_payload(self):
        self.native_fixture()
        self.assertEqual(inventory.verify_native_payload(self.package, self.payload)["payload_sha256"],
                         inventory.digest(self.payload))

    def test_native_digest_mismatch(self):
        self.native_fixture(payload=b"corrupt")
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            inventory.verify_native_payload(self.package, self.payload)

    def test_unexpected_archive_entry(self):
        self.native_fixture(extra=True)
        with self.assertRaisesRegex(ValueError, "Unexpected native archive"):
            inventory.verify_native_payload(self.package, self.payload)

    def test_empty_directory(self):
        self.payload.unlink()
        with self.assertRaisesRegex(ValueError, "Empty scan inventory"):
            inventory.file_inventory(self.scan)


if __name__ == "__main__":
    unittest.main()
