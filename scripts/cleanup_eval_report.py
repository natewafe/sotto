"""Turn cleanup_eval result files into Markdown: per-category before/after and every failure.

Usage: python -I scripts/cleanup_eval_report.py BEFORE.json AFTER.json [--failures]
The result files come from `cargo test --lib cleanup_eval -- --ignored` with SOTTO_EVAL_OUT set.
"""

import json
import sys


def load(path):
    d = json.load(open(path, encoding="utf-8"))
    return d, {r["id"]: r for r in d["results"]}


def main():
    before, b = load(sys.argv[1])
    after, a = load(sys.argv[2])
    cats = sorted({r["category"] for r in after["results"]})
    print("| Category | Before | After |")
    print("|---|---|---|")
    for c in cats:
        bo = [r for r in before["results"] if r["category"] == c]
        ao = [r for r in after["results"] if r["category"] == c]
        print(f"| {c} | {sum(r['ok'] for r in bo)}/{len(bo)} | {sum(r['ok'] for r in ao)}/{len(ao)} |")
    print(f"| **total** | **{sum(r['ok'] for r in before['results'])}/{len(before['results'])}** | "
          f"**{sum(r['ok'] for r in after['results'])}/{len(after['results'])}** |")
    # Safety: cases where words that had to be kept were lost.
    def lost(rs):
        return [r for r in rs if not r["ok"] and r["category"] != "backtrack" and r.get("why") and
                ("dropped" in r["why"] or "missing" in r["why"])]
    print(f"\nCases that lost words they had to keep (non-backtracking): before {len(lost(before['results']))}, "
          f"after {len(lost(after['results']))}")
    fixed = [i for i in a if a[i]["ok"] and i in b and not b[i]["ok"]]
    broke = [i for i in a if not a[i]["ok"] and i in b and b[i]["ok"]]
    print(f"Fixed: {len(fixed)}. Newly failing: {len(broke)} {broke}")
    if "--failures" in sys.argv:
        print("\n### Remaining failures\n")
        for r in after["results"]:
            if not r["ok"]:
                out = r["output"] if len(r["output"]) < 200 else r["output"][:200] + "..."
                inp = r["input"] if len(r["input"]) < 200 else r["input"][:200] + "..."
                print(f"- `{r['id']}` ({r['category']}/{r['sub']}): {inp!r} -> {out!r}. {r['why']}")


if __name__ == "__main__":
    main()
