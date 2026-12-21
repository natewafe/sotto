"""Generate src-tauri/student/THIRD-PARTY-NOTICES.txt for the student installer.

Contents: Handy's MIT licence (LICENSE), the Rust crates that end up in the
Windows build (from `cargo metadata`), the production npm packages bundled into
the frontend (from node_modules), and the licences of the speech models the app
can download (from @handy-computer/models/catalog.json).

Run from the repo root after `bun install`:
    python scripts/gen-notices.py
Needs `cargo` on PATH and the cargo registry already downloaded (a normal build does that).
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "src-tauri", "student", "THIRD-PARTY-NOTICES.txt")


def read(path):
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


def copyright_lines(directory):
    """First few 'Copyright' lines from a licence file in `directory`, if any."""
    try:
        names = sorted(os.listdir(directory))
    except OSError:
        return []
    found = []
    for name in names:
        if re.match(r"(license|licence|copying|unlicense|notice)", name, re.I) and os.path.isfile(
            os.path.join(directory, name)
        ):
            for line in read(os.path.join(directory, name)).splitlines():
                s = line.strip().lstrip("/#* ").strip()
                if re.match(r"copyright\b", s, re.I) and re.search(r"\d{4}|\(c\)|©", s):
                    if s not in found:
                        found.append(s)
                if len(found) >= 3:
                    return found
    return found


def rust_crates():
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked",
             "--filter-platform", "x86_64-pc-windows-msvc",
             "--manifest-path", os.path.join(ROOT, "src-tauri", "Cargo.toml")],
            text=True, encoding="utf-8",
        )
    )
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    # Walk normal (shipped) dependencies only: skip build-only and dev-only edges.
    seen, stack = set(), [root]
    while stack:
        cur = stack.pop()
        if cur in seen:
            continue
        seen.add(cur)
        for dep in nodes[cur]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    rows = []
    for pid in seen:
        if pid == root:
            continue
        p = pkgs[pid]
        rows.append((p["name"], p["version"], p.get("license") or "see crate",
                     p.get("repository") or "", copyright_lines(os.path.dirname(p["manifest_path"]))))
    return sorted(rows)


def npm_packages():
    pkg = json.loads(read(os.path.join(ROOT, "package.json")))
    seen, rows, stack = set(), [], list(pkg.get("dependencies", {}))
    while stack:
        name = stack.pop()
        if name in seen:
            continue
        seen.add(name)
        pj = os.path.join(ROOT, "node_modules", *name.split("/"), "package.json")
        if not os.path.exists(pj):
            continue
        d = json.loads(read(pj))
        lic = d.get("license") or d.get("licenses") or "see package"
        if isinstance(lic, dict):
            lic = lic.get("type", "see package")
        rows.append((name, d.get("version", ""), str(lic), copyright_lines(os.path.dirname(pj))))
        stack.extend(d.get("dependencies", {}))
    return sorted(rows)


def models():
    cat = json.loads(read(os.path.join(ROOT, "node_modules", "@handy-computer", "models", "catalog.json")))
    seen, rows = set(), []
    for m in cat["models"]:
        key = (m["name"], m.get("license", "?"), m.get("repository", ""))
        if key not in seen:
            seen.add(key)
            rows.append(key)
    return sorted(rows)


def ai_cleanup_notices():
    """The licences for local AI cleanup, kept in THIRD_PARTY_NOTICES.md at the repo root."""
    text = read(os.path.join(ROOT, "THIRD_PARTY_NOTICES.md"))
    body = text[text.index("\n## ") + 1:]
    return re.sub(r"^## (.*)$", r"\1\n" + "-" * 20, body, flags=re.M).strip() + "\n"


def main():
    out = []
    w = out.append
    w("SOTTO: THIRD-PARTY NOTICES\n" + "=" * 26)
    w("Sotto is based on Handy by CJ Pais (MIT licence), with modifications by Nathan.\n"
      "Handy's source: https://github.com/cjpais/Handy\n")
    w("1. SOTTO AND HANDY LICENCE (MIT)\n" + "-" * 32)
    w(read(os.path.join(ROOT, "LICENSE")).strip() + "\n")
    w("2. SPEECH MODELS\n" + "-" * 16)
    w("Sotto downloads a speech model the first time you use it. Models are not part of the\n"
      "installer. The models Sotto knows about, with the licence each one is published under\n"
      "(Parakeet models are CC-BY-4.0: credit NVIDIA; Whisper models are MIT: credit OpenAI;\n"
      "the Silero voice detector bundled in the app is MIT, credit Silero Team):\n")
    for name, lic, repo in models():
        w(f"  {name}  [{lic}]  https://huggingface.co/{repo}" if repo else f"  {name}  [{lic}]")
    w("")
    w("3. MICROSOFT C++ RUNTIME\n" + "-" * 24)
    w("msvcp140.dll, vcruntime140.dll and vcomp140.dll are the Microsoft Visual C++ Redistributable,\n"
      "shipped beside the program under the Microsoft Visual Studio redistribution terms.\n")
    w("4. AI CLEANUP ON THIS COMPUTER\n" + "-" * 29)
    w(ai_cleanup_notices())
    w("5. RUST LIBRARIES IN THIS BUILD\n" + "-" * 30)
    for name, ver, lic, repo, cr in rust_crates():
        w(f"  {name} {ver}  [{lic}]" + (f"  {repo}" if repo else ""))
        for c in cr:
            w(f"      {c}")
    w("")
    w("6. FRONTEND PACKAGES\n" + "-" * 20)
    for name, ver, lic, cr in npm_packages():
        w(f"  {name} {ver}  [{lic}]")
        for c in cr:
            w(f"      {c}")
    w("")
    w("Each library's full licence text is in its source repository, listed above.")
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print("wrote", OUT, os.path.getsize(OUT), "bytes")


if __name__ == "__main__":
    sys.exit(main())
