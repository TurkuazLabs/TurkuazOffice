# Dosya Yolu: REPO_ROOT/tools/collect-target-dependency-evidence.py
# Amac: Hedef platforma gore Cargo cozumleme kanitini lisans envanteri ile esler
# Modul - FileType: Tool - Python
# Version: 0.1.0
# Aciklama: Dev bagimliliklarini ayirir; gercek statik baglanti veya dagitim kaniti degildir
# Bagimli Oldugu Katman: CI -> Tool

import argparse
import json
from pathlib import Path

TARGETS = {
    "windows": "x86_64-pc-windows-msvc",
    "linux": "x86_64-unknown-linux-gnu",
    "wasm": "wasm32-unknown-unknown",
}


def reachable(metadata, root_name, include_dev=False):
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    roots = [p["id"] for p in packages.values()
             if p["name"] == root_name and p["id"] in metadata["workspace_members"]]
    if len(roots) != 1:
        raise ValueError("Expected one workspace root")
    pending = roots
    seen = set()
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(include_dev or kind.get("kind") != "dev" for kind in dep["dep_kinds"]):
                pending.append(dep["pkg"])
    return {(packages[p]["name"], packages[p]["version"]) for p in seen if packages[p].get("source")}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--inventory", type=Path, required=True)
    parser.add_argument("--metadata-dir", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    inventory = json.loads(args.inventory.read_text(encoding="utf-8"))
    records = {(p["name"], p["version"]): p for p in inventory["packages"]}
    target_sets = {}
    reports = {}
    for key, triple in TARGETS.items():
        meta = json.loads((args.metadata_dir / f"{key}.json").read_text(encoding="utf-8"))
        root = "turkuaz-office-web-bridge" if key == "wasm" else "turkuaz-office-desktop"
        normal_build = reachable(meta, root)
        with_dev = reachable(meta, root, include_dev=True)
        if not normal_build or not normal_build <= with_dev or not with_dev <= records.keys():
            raise ValueError(f"Metadata/lock identity mismatch: {key}")
        target_sets[key] = (normal_build, with_dev)
        reports[key] = {"triple": triple, "workspace_root": root,
                        "normal_and_build_count": len(normal_build),
                        "with_dev_count": len(with_dev)}
    missing = []
    for identity, package in sorted(records.items()):
        if any(n["status"] == "COLLECTED" for n in package["notice_files"]):
            continue
        missing.append({
            "name": identity[0], "version": identity[1],
            "declared_license": package["declared_license"],
            "declared_repository": package["declared_repository"],
            "declared_source_revision": package["declared_source_revision"],
            "resolution": {key: ("NORMAL_OR_BUILD" if identity in sets[0] else
                                 "DEV_REACHABLE" if identity in sets[1] else "NOT_IN_FILTERED_GRAPH")
                           for key, sets in target_sets.items()},
            "review": "NOT_REVIEWED",
        })
    result = {
        "scope": "Cargo metadata filtered target resolution; build and proc macro dependencies included; not actual linkage or exclusion proof",
        "source_sha": inventory["source_sha"],
        "lock_sha256": inventory["lock_sha256"],
        "targets": reports,
        "missing_notice_candidates": missing,
        "license_review": "NOT_RUN",
    }
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(f"Target evidence: {len(missing)} missing notice candidates across {len(reports)} graphs")


if __name__ == "__main__":
    main()
