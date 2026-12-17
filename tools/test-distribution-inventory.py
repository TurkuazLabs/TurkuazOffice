# Dosya Yolu: REPO_ROOT/tools/test-distribution-inventory.py
# Amac: Paket envanteri butunluk ve kapsam sinirlarini test eder
# Modul - FileType: Test - Python
# Version: 0.1.3
# Aciklama: Sentetik dosya ve arsiv fixture testleri
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
import hashlib
import struct
import json
from pathlib import Path
import tempfile
import subprocess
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

    def native_fixture(self, payload=b"fixture", extra=False, version="0.3.1"):
        with zipfile.ZipFile(self.package, "w") as archive:
            archive.writestr("turkuaz-package.json", json.dumps({
                "formatVersion": 2, "packageId": "com.turkuazlabs.office",
                "version": version, "entryPoint": "turkuaz-office-desktop.exe"}))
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
        self.assertEqual(inventory.verify_native_payload(self.package, self.payload, "0.3.1")["payload_sha256"],
                         inventory.digest(self.payload))

    def test_native_digest_mismatch(self):
        self.native_fixture(payload=b"corrupt")
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            inventory.verify_native_payload(self.package, self.payload, "0.3.1")

    def test_unexpected_archive_entry(self):
        self.native_fixture(extra=True)
        with self.assertRaisesRegex(ValueError, "Unexpected native archive"):
            inventory.verify_native_payload(self.package, self.payload, "0.3.1")

    def test_native_directory_inventory(self):
        self.native_fixture()
        with zipfile.ZipFile(self.package, "a") as archive:
            archive.writestr("payload/", "")
        self.assertEqual(inventory.verify_native_payload(self.package, self.payload, "0.3.1")["archive_size_bytes"],
                         self.package.stat().st_size)
        with zipfile.ZipFile(self.package, "a") as archive:
            archive.writestr("unexpected/", "")
        with self.assertRaisesRegex(ValueError, "directory inventory"):
            inventory.verify_native_payload(self.package, self.payload, "0.3.1")

    def test_native_metadata_mismatch(self):
        self.native_fixture(version="0.0.0")
        with self.assertRaisesRegex(ValueError, "metadata mismatch"):
            inventory.verify_native_payload(self.package, self.payload, "0.3.1")

    def setup_fixture(self, wrong_digest=False, magic=b"TZLOCAL1"):
        self.native_fixture()
        data = self.package.read_bytes()
        expected = bytes(32) if wrong_digest else hashlib.sha256(data).digest()
        setup = self.root / "setup.exe"
        setup.write_bytes(b"MZfixture" + data + struct.pack("<8sQ32s", magic, len(data), expected))
        return setup

    def test_setup_overlay(self):
        setup = self.setup_fixture()
        result = inventory.verify_unsigned_setup(setup, self.package)
        self.assertEqual(result["payload_sha256"], inventory.digest(self.package))
        self.assertEqual(result["publisher_authentication"], "NOT_VERIFIED")

    def test_setup_digest_mismatch(self):
        setup = self.setup_fixture(wrong_digest=True)
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            inventory.verify_unsigned_setup(setup, self.package)

    def test_unsupported_setup_footer(self):
        setup = self.setup_fixture(magic=b"TZLOCAL2")
        with self.assertRaisesRegex(ValueError, "Invalid unsigned setup footer"):
            inventory.verify_unsigned_setup(setup, self.package)

    def tracked_fixture(self):
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        subprocess.run(["git", "-C", str(self.root), "config", "core.autocrlf", "false"], check=True)
        self.lock.write_bytes(b"fixture\nversion\n")
        subprocess.run(["git", "-C", str(self.root), "add", "Cargo.lock"], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Fixture",
                        "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false",
                        "commit", "-qm", "fixture"], check=True)

    def test_tracked_lock_line_endings(self):
        self.tracked_fixture()
        original = inventory.tracked_lock_evidence(self.lock)
        self.assertEqual(original["checkout_conversion"], "IDENTICAL")
        self.lock.write_bytes(b"fixture\r\nversion\r\n")
        converted = inventory.tracked_lock_evidence(self.lock)
        self.assertEqual(converted["checkout_conversion"], "LF_TO_CRLF")
        self.assertEqual(converted["git_sha256"], original["git_sha256"])
        self.assertNotEqual(converted["working_copy_sha256"], original["working_copy_sha256"])

    def test_modified_tracked_lock_rejected(self):
        self.tracked_fixture()
        self.lock.write_bytes(b"changed\n")
        with self.assertRaisesRegex(ValueError, "differs from tracked content"):
            inventory.tracked_lock_evidence(self.lock)

    def test_empty_directory(self):
        self.payload.unlink()
        with self.assertRaisesRegex(ValueError, "Empty scan inventory"):
            inventory.file_inventory(self.scan)


if __name__ == "__main__":
    unittest.main()
