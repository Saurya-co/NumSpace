"""Build an offline bundle from a workspace's package lock and wheel cache.

This is optional and separate from the app. Usage:
    python packaging/build_offline_bundle.py <workspace> <out folder>

Writes <out>/wheels/*, <out>/packages.lock and <out>/install_offline.py.
The installer script checks every SHA-256 before running pip with --no-index.
"""
import argparse
import json
import os
import shutil
import sys


def sha256(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


INSTALLER = '''"""Install this bundle offline: python install_offline.py [python]"""
import hashlib
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
lock = json.load(open(os.path.join(HERE, "packages.lock"), encoding="utf-8"))
py = sys.argv[1] if len(sys.argv) > 1 else sys.executable
for e in lock:
    p = os.path.join(HERE, "wheels", e["file"])
    h = hashlib.sha256(open(p, "rb").read()).hexdigest()
    if h != e["sha256"]:
        raise SystemExit("SHA-256 mismatch: " + e["file"])
    subprocess.check_call(
        [py, "-m", "pip", "install", "--no-index",
         "--find-links", os.path.join(HERE, "wheels"), p])
print("Offline bundle installed.")
'''


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("workspace")
    ap.add_argument("out", help="target folder, for example a USB drive")
    a = ap.parse_args()
    lock_path = os.path.join(a.workspace, ".numspace", "packages.lock")
    cache = os.path.join(a.workspace, ".numspace", "wheels")
    if not os.path.isfile(lock_path):
        raise SystemExit("No package lock. Install a package in NumSpace first.")
    lock = json.load(open(lock_path, encoding="utf-8"))
    wheels = os.path.join(a.out, "wheels")
    os.makedirs(wheels, exist_ok=True)
    entries = []
    for e in lock:
        src = os.path.join(cache, e.get("file", ""))
        if not os.path.isfile(src) or sha256(src) != e.get("sha256"):
            raise SystemExit(f"Missing or changed cache file for {e.get('name')}")
        shutil.copy2(src, os.path.join(wheels, e["file"]))
        entries.append(e)
    with open(os.path.join(a.out, "packages.lock"), "w", encoding="utf-8") as f:
        json.dump(entries, f, indent=2)
    env_lock = os.path.join(a.workspace, ".numspace", "environment.lock")
    if os.path.isfile(env_lock):
        shutil.copy2(env_lock, os.path.join(a.out, "environment.lock"))
    with open(os.path.join(a.out, "install_offline.py"), "w", encoding="utf-8") as f:
        f.write(INSTALLER)
    print(f"Wrote offline bundle for {len(entries)} package(s) to {a.out}")


if __name__ == "__main__":
    main()
