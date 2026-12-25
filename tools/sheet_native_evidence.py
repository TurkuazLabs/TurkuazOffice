# Dosya Yolu: REPO_ROOT/tools/sheet_native_evidence.py
# Amac: Sentetik Sheet recovery TKO ve metadata butunlugunu dogrular
# Modul - FileType: Test Tool - Python
# Version: 0.1.1
# Aciklama: Exact revision, typed cell, schema ve SHA-256 kaniti
# Bagimli Oldugu Katman: CI -> Native WebView -> TKO

import hashlib
import io
import re
import zipfile

import yaml

MAX_FIXTURE_BYTES = 2 * 1024 * 1024
ENTRIES = {"manifest.yml", "content/sheet.yml"}


def verify_snapshot(package, metadata, expected_revision, expected_cells):
    if not 0 < len(package) <= MAX_FIXTURE_BYTES or not 0 < len(metadata) <= MAX_FIXTURE_BYTES:
        raise ValueError("Recovery fixture exceeds test limit")
    record = yaml.safe_load(metadata)
    if not isinstance(record, dict) or type(record.get("recovery_revision")) is not int:
        raise ValueError("Invalid recovery metadata")
    if record["recovery_revision"] < expected_revision:
        return None
    snapshot_id = record.get("snapshot_id")
    if not isinstance(snapshot_id, str) or not re.fullmatch(r"[0-9]+-[0-9]+-[0-9]+-2", snapshot_id):
        raise ValueError("Expected versioned recovery snapshot ID")
    package_sha256 = hashlib.sha256(package).hexdigest()
    if record.get("package_sha256") != package_sha256:
        raise ValueError("Recovery package SHA256 mismatch or missing digest")
    with zipfile.ZipFile(io.BytesIO(package)) as archive:
        entries = archive.infolist()
        if (len(entries) != len(ENTRIES) or {item.filename for item in entries} != ENTRIES
                or any(item.file_size > MAX_FIXTURE_BYTES for item in entries)
                or archive.testzip() is not None):
            raise ValueError("Invalid recovery archive inventory or CRC")
        manifest = yaml.safe_load(archive.read("manifest.yml"))
        content = yaml.safe_load(archive.read("content/sheet.yml"))
    if (record["recovery_revision"] != expected_revision
            or manifest["revision"] != expected_revision or content["revision"] != expected_revision
            or manifest["format_version"] != 1 or manifest["document_kind"] != "sheet"
            or any(item["schema_version"] != 1 for item in (record, manifest, content))
            or not content["id"] or record["document_id"] != content["id"]
            or manifest["document_id"] != content["id"]
            or record["title"] != content["title"]
            or record["created_by_app_version"] != manifest["created_by_app_version"]
            or record["source_path"] is not None or record["persisted_revision"] != 0):
        raise ValueError("Recovery identity, schema or revision mismatch")
    worksheets = content["worksheets"]
    if len(worksheets) != 1:
        raise ValueError("Unexpected worksheet inventory")
    cells = {}
    for item in worksheets[0]["cells"]:
        address = item["address"]
        key = (address["row"], address["column"])
        if key in cells:
            raise ValueError("Duplicate recovery cell")
        cells[key] = item["value"]
    if cells != expected_cells:
        raise ValueError("Recovery typed cells mismatch")
    return {"snapshot_id": snapshot_id, "document_id": content["id"], "revision": expected_revision,
            "cell_count": len(cells),
            "package_sha256": package_sha256,
            "metadata_sha256": hashlib.sha256(metadata).hexdigest()}
