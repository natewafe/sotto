"""Time local AI cleanup against input length: cold and warm, CPU and GPU, with and without ngram-cache.

Usage (developer tool, standard library only):
  python -I scripts/cleanup_speed.py --server <llama-server.exe> --model <file.gguf> \
      --device cpu|Vulkan0|Vulkan1 [--spec] [--parallel N] [--part-words N] [--repeat 3] [--out file.json]

Starts llama-server with the app's arguments (managers/llm_server.rs `server_args`), sends the
OpenWhispr tuned prompt and generated text of 5, 15, 40, 100, 300, 600 and 1500 words. "cold" is
the first request after start (model loaded, prompt not cached); "warm" is the median of the
repeats. With --part-words, long text is split at sentence ends like the app does and the parts
are sent one after another (or --parallel N at once, which needs the server started with N slots).
Nothing leaves 127.0.0.1. Timings on a busy machine are noisy: compare runs made back to back.
"""

import argparse
import concurrent.futures
import json
import os
import random
import socket
import statistics
import subprocess
import sys
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROMPT = open(os.path.join(ROOT, "src-tauri", "src", "local_cleanup_openwhispr_prompt.txt"), encoding="utf-8").read().strip()
LENGTHS = [5, 15, 40, 100, 300, 600, 1500]

WORDS = ("the team talked about the garden by the river before lunch and um the new intern fixed "
         "the broken heater on tuesday afternoon while everyone else waited so we decided to "
         "postpone the spring fundraiser until the weather gets better next month").split()


def text_of(n, seed):
    rng = random.Random(seed)
    out, words = [], 0
    while words < n:
        k = min(rng.randint(8, 16), n - words)
        s = " ".join(rng.choice(WORDS) for _ in range(k))
        out.append(s[0].upper() + s[1:] + ".")
        words += k
    return " ".join(out)


def split_parts(text, max_words):
    words = text.split()
    parts, start = [], 0
    while start < len(words):
        limit = min(start + max_words, len(words))
        if limit == len(words):
            parts.append(" ".join(words[start:]))
            break
        cut = next((i + 1 for i in range(limit - 1, start - 1, -1) if words[i].endswith((".", "?", "!"))), limit)
        parts.append(" ".join(words[start:cut]))
        start = cut
    return parts


def max_tokens_for(text):
    return min(1500, (len(text.strip()) // 3 + 1) * 3 // 2 + 64)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def post(port, body):
    req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", data=json.dumps(body).encode(),
                                 headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=600) as r:
        return json.loads(r.read())


def clean(port, text):
    body = {"messages": [{"role": "system", "content": PROMPT},
                         {"role": "user", "content": f"<transcript>\n{text}\n</transcript>"}],
            "temperature": 0, "max_tokens": max_tokens_for(text), "cache_prompt": True,
            "chat_template_kwargs": {"enable_thinking": False}}
    d = post(port, body)
    return d["choices"][0].get("finish_reason"), d.get("timings", {})


def run_text(port, text, part_words, parallel):
    t = time.perf_counter()
    parts = split_parts(text, part_words) if part_words else [text]
    reasons = []
    if parallel > 1:
        with concurrent.futures.ThreadPoolExecutor(parallel) as ex:
            reasons = [r for r, _ in ex.map(lambda p: clean(port, p), parts)]
    else:
        for p in parts:
            reasons.append(clean(port, p)[0])
    return time.perf_counter() - t, len(parts), reasons


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--server", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--device", default="cpu")
    ap.add_argument("--spec", action="store_true")
    ap.add_argument("--parallel", type=int, default=1)
    ap.add_argument("--ctx", type=int, default=4096)
    ap.add_argument("--part-words", type=int, default=0)
    ap.add_argument("--repeat", type=int, default=3)
    ap.add_argument("--lengths", default=",".join(map(str, LENGTHS)))
    ap.add_argument("--threads", type=int, default=0)
    ap.add_argument("--out")
    a = ap.parse_args()

    port = free_port()
    args = [a.server, "--model", a.model, "--host", "127.0.0.1", "--port", str(port), "--ctx-size", str(a.ctx),
            "--parallel", str(a.parallel), "--no-webui", "--reasoning", "off", "--cache-ram", "64"]
    if a.device == "cpu":
        args += ["--device", "none", "--n-gpu-layers", "0"]
    else:
        args += ["--device", a.device, "--n-gpu-layers", "99"]
    if a.spec:
        args += ["--spec-type", "ngram-cache", "--spec-draft-n-max", "32"]
    if a.threads:
        args += ["--threads", str(a.threads)]
    t0 = time.perf_counter()
    proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    rows = []
    try:
        while True:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=0.25) as r:
                    if r.status == 200:
                        break
            except OSError:
                pass
            if proc.poll() is not None:
                sys.exit(f"llama-server exited with {proc.returncode}")
            time.sleep(0.05)
        load = time.perf_counter() - t0
        print(f"device={a.device} spec={a.spec} parallel={a.parallel} part_words={a.part_words} ctx={a.ctx} load={load:.2f}s")
        for i, n in enumerate(int(x) for x in a.lengths.split(",")):
            # "first": a text the server has not seen (only the system prompt
            # may be cached). Each warm repeat is a new text of the same
            # length, so only the system prompt is reused, as in real use.
            cold, parts, reasons = run_text(port, text_of(n, i), a.part_words, a.parallel)
            warm = []
            for r in range(a.repeat):
                s, _, rr = run_text(port, text_of(n, 1000 + 10 * i + r), a.part_words, a.parallel)
                reasons += rr
                warm.append(s)
            row = {"words": n, "parts": parts, "first_s": round(cold, 3), "warm_median_s": round(statistics.median(warm), 3),
                   "warm_min_s": round(min(warm), 3), "cut_off": any(r == "length" for r in reasons)}
            rows.append(row)
            print(json.dumps(row))
        if a.out:
            json.dump({"args": vars(a), "load_s": load, "rows": rows}, open(a.out, "w"), indent=1)
    finally:
        proc.kill()
        proc.wait()


if __name__ == "__main__":
    main()
