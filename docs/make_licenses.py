"""Writes THIRD-PARTY-LICENSES.txt with what goes inside the exe: python docs/make_licenses.py"""
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).parent.parent
TARGET = "x86_64-pc-windows-msvc"
run = lambda *a: subprocess.run(["cargo", *a], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True).stdout

used = {tuple(l.split()[:2]) for l in run("tree", "-e", "normal", "--target", TARGET, "--prefix", "none").splitlines() if l}
packages = [p for p in json.loads(run("metadata", "--format-version", "1", "--filter-platform", TARGET))["packages"]
            if (p["name"], "v" + p["version"]) in used and p["source"]]
folder = lambda name: next(Path(p["manifest_path"]).parent for p in all_packages if p["name"] == name)
all_packages = json.loads(run("metadata", "--format-version", "1"))["packages"]

texts = {}  # licence text -> who uses it


def add(who, path):
    text = "\n".join(l.rstrip() for l in path.read_text(encoding="utf-8", errors="replace").strip().splitlines())
    texts.setdefault(text, []).append(who)


add("SQLCipher", folder("sqlcipher-src") / "sqlcipher" / "LICENSE-sqlcipher")
add("OpenSSL", folder("openssl-src") / "openssl" / "LICENSE.txt")
add("Onest (font)", ROOT / "fonts" / "LICENSE-Onest.txt")
add("DM Mono (font)", ROOT / "fonts" / "LICENSE-DM-Mono.txt")
missing = []
for p in sorted(packages, key=lambda p: p["name"]):
    files = [f for f in Path(p["manifest_path"]).parent.iterdir()
             if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))]
    for f in files:
        add(f"{p['name']} {p['version']}", f)
    if not files:
        missing.append(p["name"])

out = ["Cliparium includes the following open source work.\n"]
out += [f"- {p['name']} {p['version']} ({p['license']}) {p['repository'] or ''}" for p in sorted(packages, key=lambda p: p["name"])]
out += ["- SQLCipher (BSD-3-Clause) https://github.com/sqlcipher/sqlcipher", "- OpenSSL (Apache-2.0) https://www.openssl.org",
        "- Onest and DM Mono fonts (OFL-1.1)", ""]
for text, who in texts.items():
    out += ["=" * 80, ", ".join(dict.fromkeys(who)), "=" * 80, "", text, ""]
(ROOT / "THIRD-PARTY-LICENSES.txt").write_text("\n".join(out), encoding="utf-8", newline="\n")
print(len(packages), "crates;", len(texts), "texts; without a licence file:", missing)
