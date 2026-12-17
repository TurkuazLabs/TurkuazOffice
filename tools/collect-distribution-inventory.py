# Dosya Yolu: REPO_ROOT/tools/collect-distribution-inventory.py
# Amac: Gercek preview paketi ve taranan dosyalari SHA256 ile baglar
# Modul - FileType: Tool - Python
# Version: 0.1.3
# Aciklama: Paket dosya envanteri, SBOM kapsam siniri ve build kimligi
# Bagimli Oldugu Katman: CI -> Tool

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import struct
import zipfile

MAX_PACKAGE_METADATA_BYTES = 65536
LOCAL_SETUP_MAGIC = b"TZLOCAL1"
LOCAL_SETUP_FOOTER = struct.Struct("<8sQ32s")
COPY_BYTES = 64 * 1024


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def file_inventory(root):
    root = root.resolve(strict=True)
    if not root.is_dir():
        raise ValueError("Scan root must be a directory")
    records = []
    for directory, dirs, files in os.walk(root, followlinks=False):
        for name in sorted(dirs + files):
            path = Path(directory) / name
            relative = path.relative_to(root).as_posix()
            if path.is_symlink():
                records.append({"path": relative, "type": "symlink", "target": os.readlink(path)})
            elif path.is_file():
                records.append({"path": relative, "type": "file",
                                "size_bytes": path.stat().st_size, "sha256": digest(path)})
            elif not path.is_dir():
                raise ValueError(f"Unsupported file type: {relative}")
    if not any(record["type"] == "file" for record in records):
        raise ValueError("Empty scan inventory")
    return sorted(records, key=lambda record: record["path"])


def verify_native_payload(package, payload, product_version):
    with zipfile.ZipFile(package) as archive:
        files = [entry for entry in archive.infolist() if not entry.is_dir()]
        directories = [entry.filename for entry in archive.infolist() if entry.is_dir()]
        if directories not in ([], ["payload/"]):
            raise ValueError("Unexpected native archive directory inventory")
        names = sorted(entry.filename for entry in files)
        if names != ["payload/turkuaz-office-desktop.exe", "turkuaz-package.json"]:
            raise ValueError("Unexpected native archive file inventory")
        meta = archive.getinfo("turkuaz-package.json")
        if not 0 < meta.file_size <= MAX_PACKAGE_METADATA_BYTES:
            raise ValueError("Invalid native archive metadata size")
        metadata = json.loads(archive.read(meta))
        if (metadata.get("formatVersion"), metadata.get("packageId"),
                metadata.get("version"), metadata.get("entryPoint")) != (
                    2, "com.turkuazlabs.office", product_version, "turkuaz-office-desktop.exe"):
            raise ValueError("Native archive metadata mismatch")
        exe = archive.getinfo("payload/turkuaz-office-desktop.exe")
        if exe.file_size != payload.stat().st_size:
            raise ValueError("Native archive payload size mismatch")
        with archive.open(exe) as stream:
            embedded_digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if embedded_digest != digest(payload):
            raise ValueError("Native archive payload digest mismatch")
        return {"archive_sha256": digest(package), "archive_size_bytes": package.stat().st_size,
                "payload_sha256": embedded_digest,
                "entries": [{"path": e.filename, "size_bytes": e.file_size} for e in files]}


def verify_unsigned_setup(setup, package):
    # Contract of the pinned installer build-native-setup without wizard options.
    # This is integrity evidence only, not Authenticode or publisher authentication.
    size = setup.stat().st_size
    package_size = package.stat().st_size
    if not 0 < package_size < size - LOCAL_SETUP_FOOTER.size:
        raise ValueError("Invalid local setup package size")
    with setup.open("rb") as stream:
        if stream.read(2) != b"MZ":
            raise ValueError("Invalid setup executable header")
        stream.seek(-LOCAL_SETUP_FOOTER.size, os.SEEK_END)
        magic, length, expected = LOCAL_SETUP_FOOTER.unpack(stream.read(LOCAL_SETUP_FOOTER.size))
        offset = size - LOCAL_SETUP_FOOTER.size - length
        if magic != LOCAL_SETUP_MAGIC or length != package_size or offset < 2:
            raise ValueError("Invalid unsigned setup footer")
        stream.seek(offset)
        remaining = length
        hasher = hashlib.sha256()
        while remaining:
            chunk = stream.read(min(remaining, COPY_BYTES))
            if not chunk:
                raise ValueError("Truncated embedded package")
            hasher.update(chunk)
            remaining -= len(chunk)
        actual = hasher.hexdigest()
        if actual != expected.hex() or actual != digest(package):
            raise ValueError("Embedded setup package digest mismatch")
    return {"format": LOCAL_SETUP_MAGIC.decode("ascii"), "payload_offset": offset,
            "payload_size_bytes": length, "payload_sha256": actual,
            "publisher_authentication": "NOT_VERIFIED"}


def collect(package, scan_root, sbom, locks):
    bom = json.loads(sbom.read_text(encoding="utf-8-sig"))
    if bom.get("bomFormat") != "CycloneDX" or not isinstance(bom.get("components", []), list):
        raise ValueError("Invalid CycloneDX report")
    components = bom.get("components", [])
    return {
        "scope": "built preview package and scanner-visible components",
        "package": {"name": package.name, "size_bytes": package.stat().st_size, "sha256": digest(package)},
        "sbom": {"name": sbom.name, "sha256": digest(sbom), "component_count": len(components)},
        "scan_files": file_inventory(scan_root),
        "locks": [{"path": path.as_posix(), "sha256": digest(path)} for path in locks],
        "static_linkage_coverage": "UNKNOWN",
        "license_review": "NOT_RUN",
        "runtime_test": "NOT_RUN",
        "production_approved": False,
    }


def tracked_lock_evidence(path):
    # Read the Git object as bytes; the runner checkout can use CRLF on Windows.
    # Accept only exact bytes or a CRLF expansion of the committed LF bytes.
    path = path.resolve(strict=True)
    root = Path(subprocess.check_output(
        ["git", "-C", str(path.parent), "rev-parse", "--show-toplevel"], text=True).strip())
    relative = path.relative_to(root).as_posix()
    oid = subprocess.check_output(
        ["git", "-C", str(root), "rev-parse", f"HEAD:{relative}"], text=True).strip()
    canonical = subprocess.check_output(["git", "-C", str(root), "cat-file", "blob", oid])
    actual = path.read_bytes()
    if actual == canonical:
        conversion = "IDENTICAL"
    elif b"\r" not in canonical and actual == canonical.replace(b"\n", b"\r\n"):
        conversion = "LF_TO_CRLF"
    else:
        raise ValueError(f"Lock working copy differs from tracked content: {relative}")
    return {"git_blob": oid, "git_sha256": hashlib.sha256(canonical).hexdigest(),
            "working_copy_sha256": hashlib.sha256(actual).hexdigest(),
            "checkout_conversion": conversion}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--scan-root", type=Path, required=True)
    parser.add_argument("--sbom", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--lock", type=Path, action="append", required=True)
    parser.add_argument("--native-package", type=Path)
    parser.add_argument("--native-payload", type=Path)
    args = parser.parse_args()
    report = collect(args.package, args.scan_root, args.sbom, args.lock)
    for path, record in zip(args.lock, report["locks"], strict=True):
        record.update(tracked_lock_evidence(path))
    if bool(args.native_package) != bool(args.native_payload):
        parser.error("Native package and payload must be provided together")
    product_version = json.loads(Path("apps/desktop/package.json").read_text(encoding="utf-8"))["version"]
    if args.native_package:
        report["channel"] = "unsigned-ci-preview"
        report["installer_version"] = "0.2.24"
        report["runner_arch"] = os.environ["RUNNER_ARCH"]
        report["native_archive"] = verify_native_payload(args.native_package, args.native_payload, product_version)
        report["unsigned_setup_overlay"] = verify_unsigned_setup(args.package, args.native_package)
        report["installer_source_sha"] = subprocess.check_output(
            ["git", "-C", "turkuaz-installer-source", "rev-parse", "HEAD"], text=True).strip()
        if report["installer_source_sha"] != "10101dee8b6efe4775f5cf72aa05f3a3da934bfa":
            raise ValueError("Unexpected installer source")
    report["checkout_sha"] = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    report["event_sha"] = os.environ["GITHUB_SHA"]
    report["pr_head_sha"] = os.environ.get("PR_HEAD_SHA") or None
    report["run_id"] = os.environ["GITHUB_RUN_ID"]
    report["run_attempt"] = os.environ["GITHUB_RUN_ATTEMPT"]
    report["scanner"] = "syft 1.44.0"
    report["product_version"] = product_version
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Package inventory: {len(report['scan_files'])} file records; "
          f"{report['sbom']['component_count']} scanner-visible components; static coverage UNKNOWN")


if __name__ == "__main__":
    main()
