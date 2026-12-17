# Dosya Yolu: REPO_ROOT/tools/test-rust-license-inventory.py
# Amac: Lisans envanteri checksum ve kimlik kontrollerini test eder
# Modul - FileType: Test - Python
# Version: 0.2.1
# Aciklama: Sentetik paket arsivi ile olumlu ve olumsuz fixture testleri
# Bagimli Oldugu Katman: Test -> Tool

import importlib.util
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
import zipfile
import hashlib
import json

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
                source=inventory.REGISTRY, checksum=None, notices=None):
        with tarfile.open(self.archive, "w:gz") as tar:
            data = f'[package]\nname = "{manifest_name}"\nversion = "1.0.0"\n{declaration}'.encode()
            member = tarfile.TarInfo("fixture-1.0.0/Cargo.toml")
            member.size = len(data)
            tar.addfile(member, io.BytesIO(data))
            for relative, data in (notices if notices is not None else [("LICENSE", b"synthetic fixture")]):
                member = tarfile.TarInfo("fixture-1.0.0/" + relative)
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

    def notice_report(self):
        archive = self.root / "notice.zip"
        with zipfile.ZipFile(archive, "w") as output:
            result = inventory.collect(self.lock, self.root, output)
        return result, archive

    def test_notice_bytes_and_mapping(self):
        self.fixture(notices=[("LICENSE-MIT", b"exact\nbytes"), ("LICENSES/Apache-2.0.txt", b"apache"),
                              ("src/unrelated.txt", b"ignore")])
        report, archive = self.notice_report()
        self.assertEqual(report["notice_files_collected"], 2)
        self.assertEqual(report["packages_without_collected_notice"], 0)
        with zipfile.ZipFile(archive) as output:
            for record in report["packages"][0]["notice_files"]:
                self.assertEqual(hashlib.sha256(output.read(record["archive_path"])).hexdigest(), record["sha256"])
            self.assertEqual(len(output.namelist()), 2)

    def test_declared_nested_license(self):
        self.fixture('license-file = "legal/custom.txt"\n', notices=[("legal/custom.txt", b"custom")])
        report, _ = self.notice_report()
        self.assertEqual(report["notice_files_collected"], 1)
        self.assertEqual(report["packages"][0]["notice_files"][0]["source_path"], "legal/custom.txt")

    def test_missing_notice_is_not_approval(self):
        self.fixture(notices=[])
        report, _ = self.notice_report()
        self.assertEqual(report["packages_without_collected_notice"], 1)
        self.assertEqual(report["license_review"], "NOT_RUN")

    def test_oversized_notice_recorded(self):
        self.fixture(notices=[("LICENSE", b"x" * (inventory.MAX_NOTICE_BYTES + 1))])
        report, _ = self.notice_report()
        self.assertEqual(report["notice_files_skipped"], 1)
        self.assertEqual(report["packages_without_collected_notice"], 1)

    def test_traversal_not_collected(self):
        self.fixture(notices=[("../LICENSE", b"outside"), ("LICENSE", b"inside")])
        report, archive = self.notice_report()
        self.assertEqual(report["notice_files_collected"], 1)
        with zipfile.ZipFile(archive) as output:
            self.assertEqual(output.namelist(), ["fixture@1.0.0/file-0001"])
            self.assertEqual(output.read(output.namelist()[0]), b"inside")

    def test_source_revision_metadata(self):
        self.fixture(notices=[(".cargo_vcs_info.json", json.dumps({
            "git": {"sha1": "a" * 40}, "path_in_vcs": "crates/fixture"}).encode())])
        result = inventory.collect(self.lock, self.root)
        self.assertEqual(result["packages"][0]["declared_source_revision"],
                         {"commit": "a" * 40, "path_in_vcs": "crates/fixture", "dirty": False})

    def test_unsafe_source_path_not_accepted(self):
        self.fixture(notices=[(".cargo_vcs_info.json", json.dumps({
            "git": {"sha1": "a" * 40}, "path_in_vcs": "../outside"}).encode())])
        result = inventory.collect(self.lock, self.root)
        self.assertIsNone(result["packages"][0]["declared_source_revision"])

    def test_unsupported_registry(self):
        self.fixture(source="registry+https://example.invalid")
        with self.assertRaisesRegex(ValueError, "Unsupported locked package"):
            inventory.collect(self.lock, self.root)


if __name__ == "__main__":
    unittest.main()
