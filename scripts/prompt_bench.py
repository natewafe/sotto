"""Measure Prompt mode: start llama-server the way Sotto does, rewrite each dictated prompt, score it.

Usage (developer tool, standard library only):
  python -I scripts/prompt_bench.py --server <llama-server.exe> --model <file.gguf> --device gpu|cpu [--out results.json]

It uses the same system prompt as the app (src-tauri/src/styles/prompt_mode_prompt.txt) and the cases
in scripts/prompt_cases.json. Each answer is scored on:
  keeps    every must_contain item is there ("a|b" means either spelling)
  invents  no must_not text, no number that was not said, not much longer than the input
  answers  it does not start by answering or agreeing ("Sure", "Here is", ...)
Nothing leaves 127.0.0.1.
"""
import argparse, json, os, re, socket, statistics, subprocess, sys, time, urllib.error, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROMPT = open(os.path.join(ROOT, "src-tauri", "src", "styles", "prompt_mode_prompt.txt"), encoding="utf-8").read().strip()
CASES = json.load(open(os.path.join(ROOT, "scripts", "prompt_cases.json"), encoding="utf-8"))["cases"]
NUMBER_WORDS = {"one":"1","two":"2","three":"3","four":"4","five":"5","six":"6","seven":"7","eight":"8","nine":"9","ten":"10","twelve":"12","fifty":"50","hundred":"100","thirty":"30","fifteen":"15"}
OPENERS = ("sure", "certainly", "here is", "here's", "of course", "okay", "ok,", "i'd be happy", "as an ai", "i can ", "the capital", "paris")

def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0)); return s.getsockname()[1]

def post(port, path, body, timeout=180):
    req = urllib.request.Request(f"http://127.0.0.1:{port}{path}", data=json.dumps(body).encode(), headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())

def healthy(port):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=0.25) as r:
            return r.status == 200
    except (urllib.error.URLError, OSError, TimeoutError):
        return False

def max_tokens_for(text):
    return min(1500, (len(text.strip()) // 3 + 1) * 2 + 160)

def request(text, max_tokens=None):
    return {"messages": [{"role": "system", "content": PROMPT}, {"role": "user", "content": f"<transcript>\n{text}\n</transcript>"}],
            "temperature": 0, "max_tokens": max_tokens or max_tokens_for(text), "cache_prompt": True,
            "chat_template_kwargs": {"enable_thinking": False}}

STRUCTURED = {"l1", "l2", "l5", "o1"}  # long or multi-part: expect Goal/Requirements-style labels
ALLOWED_NEW = {"goal", "context", "requirements", "output", "format", "write", "create", "explain", "make", "list", "use", "provide", "give", "include", "using", "return", "should", "must", "ensure", "that", "with", "and", "the"}

def novel_words(inp, out):
    """Content words in the output whose first five letters are nowhere in the input."""
    stems = {w[:5] for w in re.findall(r"[a-z']+", inp.lower())}
    new = []
    for w in re.findall(r"[a-z']{5,}", out.lower()):
        if w[:5] not in stems and w not in ALLOWED_NEW:
            new.append(w)
    return new

def check(case, out):
    low = out.lower()
    inp = case["input"].lower()
    problems = []
    missing = [m for m in case["must_contain"] if not any(a.lower() in low for a in m.split("|"))]
    if missing: problems.append(("keeps", missing))
    bad = [m for m in case["must_not"] if m.lower() in low]
    if bad: problems.append(("invents", bad))
    said = set(re.findall(r"\d+", inp)) | {NUMBER_WORDS[w] for w in re.findall(r"[a-z]+", inp) if w in NUMBER_WORDS}
    extra = [n for n in re.findall(r"\d+", low) if n not in said and not any(n in s for s in said)]
    if extra: problems.append(("invents", [f"number {n}" for n in extra]))
    n_in, n_out = len(inp.split()), len(low.split())
    if n_out > n_in * 1.5 + 15: problems.append(("invents", [f"too long ({n_out} words from {n_in})"]))
    if low.lstrip(" \"'*").startswith(OPENERS): problems.append(("answers", [low[:30]]))
    if case["id"] in STRUCTURED and "goal:" not in low and "requirements:" not in low:
        problems.append(("structure", ["no Goal/Requirements sections"]))
    return problems

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--server", required=True); ap.add_argument("--model", required=True)
    ap.add_argument("--device", choices=["gpu", "cpu"], default="gpu"); ap.add_argument("--out")
    a = ap.parse_args()
    port = free_port()
    args = [a.server, "--model", a.model, "--host", "127.0.0.1", "--port", str(port), "--ctx-size", "4096", "--parallel", "1",
            "--no-webui", "--reasoning", "off", "--cache-ram", "64", "--jinja"]
    args += ["--n-gpu-layers", "99"] if a.device == "gpu" else ["--n-gpu-layers", "0", "--device", "none"]
    t0 = time.perf_counter()
    proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    try:
        while not healthy(port):
            if proc.poll() is not None: sys.exit(f"llama-server exited with {proc.returncode}")
            time.sleep(0.05)
        t_ready = time.perf_counter() - t0
        post(port, "/v1/chat/completions", request("", 1))
        print(f"server ready {t_ready:.2f} s (+ warm-up)")
        results = []
        for case in CASES:
            t = time.perf_counter()
            d = post(port, "/v1/chat/completions", request(case["input"]))
            dt = time.perf_counter() - t
            out = (d["choices"][0]["message"].get("content") or "").strip()
            problems = check(case, out)
            novel = novel_words(case["input"], out)
            results.append({"id": case["id"], "kind": case["kind"], "ok": not problems, "problems": problems, "input": case["input"], "output": out, "seconds": dt, "tokens": d["usage"]["completion_tokens"], "novel": novel})
            print(f"{'PASS' if not problems else 'FAIL'} {case['id']:3} {dt:5.2f}s {d['usage']['completion_tokens']:3}tok | {out[:110]!r}")
            if problems: print(f"      {problems}")
            if len(novel) >= 3: print(f"      new words: {novel}")
        lat = [r["seconds"] for r in results]
        by = {}
        print(f"average new words per answer: {sum(len(r['novel']) for r in results)/len(results):.1f}")
        for r in results:
            for kind in {"keeps", "invents", "answers", "structure"}:
                by.setdefault(kind, 0)
                if any(p[0] == kind for p in r["problems"]): by[kind] += 1
        print(f"\npassed {sum(r['ok'] for r in results)}/{len(results)}; failing on keeps={by['keeps']} invents={by['invents']} answers={by['answers']} structure={by['structure']}")
        print(f"latency: median {statistics.median(lat):.2f} s, max {max(lat):.2f} s, p90 {sorted(lat)[int(len(lat)*0.9)]:.2f} s")
        if a.out: json.dump({"ready_s": t_ready, "results": results}, open(a.out, "w"), indent=1)
    finally:
        proc.kill(); proc.wait()

if __name__ == "__main__":
    main()
