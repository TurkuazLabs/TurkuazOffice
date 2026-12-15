# Dosya Yolu: REPO_ROOT/tools/collect-rust-license-inventory.py
# Amac: Cargo.lock paketlerinin dogrulanmis arsivlerinden lisans bildirimlerini toplar
# Modul - FileType: Tool - Python
# Version: 0.1.0
# Aciklama: Paket checksum ve kimlik dogrulama; lisans kabul karari vermez
# Bagimli Oldugu Katman: CI -> Tool

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import tarfile
import tomllib

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
MAX_MANIFEST_BYTES = 1024 * 1024
SAFE_ID = re.compile(r"[A-Za-z0-9_.+-]+")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def collect(lock_path, cargo_home):
    lock = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    cache = cargo_home / "registry" / "cache"
    records = []
    for package in lock["package"]:
        if "source" not in package:
            continue
        name, version = package["name"], package["version"]
        checksum = package.get("checksum", "")
        if (package["source"] != REGISTRY or not re.fullmatch(r"[a-f0-9]{64}", checksum)
                or not all(SAFE_ID.fullmatch(value) and value not in {".", ".."}
                           for value in (name, version))):
            raise ValueError("Unsupported locked package identity or source")
        identity = f"{name}-{version}"
        candidates = sorted(cache.glob(f"*/{identity}.crate"))
        archive = next((path for path in candidates if sha256(path) == checksum), None)
        if archive is None:
            raise ValueError(f"Missing checksum-verified archive: {identity}")
        with tarfile.open(archive, "r:gz") as tar:
            member = tar.getmember(f"{identity}/Cargo.toml")
            if not member.isfile() or not 0 < member.size <= MAX_MANIFEST_BYTES:
                raise ValueError(f"Invalid package manifest: {identity}")
            with tar.extractfile(member) as stream:
                manifest = tomllib.loads(stream.read(MAX_MANIFEST_BYTES + 1).decode("utf-8"))
            metadata = manifest["package"]
            if (metadata["name"], metadata["version"]) != (name, version):
                raise ValueError(f"Manifest identity mismatch: {identity}")
            expression = metadata.get("license")
            license_file = metadata.get("license-file")
            if expression is not None and not isinstance(expression, str):
                raise ValueError(f"Invalid license declaration: {identity}")
            if license_file is not None and not isinstance(license_file, str):
                raise ValueError(f"Invalid license-file declaration: {identity}")
            file_present = False
            if license_file:
                relative = PurePosixPath(license_file)
                if not relative.is_absolute() and ".." not in relative.parts:
                    try:
                        file_present = tar.getmember(f"{identity}/{relative}").isfile()
                    except KeyError:
                        pass
            records.append({
                "name": name,
                "version": version,
                "archive_sha256": checksum,
                "declared_license": expression,
                "declared_license_file": license_file,
                "license_file_present": file_present,
                "review": "NOT_REVIEWED",
            })
    if not records or len({(p["name"], p["version"]) for p in records}) != len(records):
        raise ValueError("Empty or ambiguous registry package inventory")
    records.sort(key=lambda p: (p["name"], p["version"]))
    return {
        "scope": "checksum-verified registry archive declarations; not legal approval",
        "lock_sha256": sha256(lock_path),
        "registry_package_count": len(records),
        "without_declared_license": sum(not p["declared_license"] for p in records),
        "without_license_evidence": sum(not p["declared_license"] and not p["license_file_present"] for p in records),
        "license_review": "NOT_RUN",
        "packages": records,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", type=Path, required=True)
    parser.add_argument("--cargo-home", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    report = collect(args.lock, args.cargo_home)
    report["source_sha"] = os.environ.get("EXPECTED_HEAD")
    report["run_id"] = os.environ.get("GITHUB_RUN_ID")
    report["run_attempt"] = os.environ.get("GITHUB_RUN_ATTEMPT")
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Rust registry packages: {report['registry_package_count']}; "
          f"missing license evidence: {report['without_license_evidence']}; review NOT_RUN")


if __name__ == "__main__":
    main()
