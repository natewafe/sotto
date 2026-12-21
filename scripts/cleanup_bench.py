"""Measure local AI cleanup: start llama-server the way Sotto does, time it, score the test sentences.

Usage (developer tool, standard library only):
  python -I scripts/cleanup_bench.py --server <llama-server.exe> --model <file.gguf> --device gpu|cpu [--out results.json]

It reads the same prompt the app uses (src-tauri/src/local_cleanup_prompt.txt) and the
cases in scripts/cleanup_cases.json. The request matches `local_cleanup::request_body`
in the app: temperature 0, thinking off, cached prompt, output capped near the input length.
Nothing leaves 127.0.0.1.
"""

import argparse
import json
import os
import socket
import statistics
import subprocess
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PROMPT_FILES = {"sotto": "local_cleanup_prompt.txt", "openwhispr": "local_cleanup_openwhispr_prompt.txt"}
PROMPT = ""  # set in main() from --prompt
CASES = json.load(open(os.path.join(ROOT, "scripts", "cleanup_cases.json"), encoding="utf-8"))["cases"]


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def post(port, path, body, timeout=120):
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}{path}",
        data=json.dumps(body).encode(),
        headers={"content-type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())


def healthy(port):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=0.25) as r:
            return r.status == 200
    except (urllib.error.URLError, OSError, TimeoutError):
        return False


def memory(pid):
    if os.name != "nt":
        return "unknown"
    row = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/FO", "CSV", "/NH"],
                         capture_output=True, text=True).stdout.strip()
    return row.split('","')[-1].strip('"') if row else "unknown"


def max_tokens_for(text):
    # Same rule as the app (local_cleanup::max_tokens_for): about 3 letters per
    # token, half as much again plus 64, never more than 1500.
    input_tokens = len(text.strip()) // 3 + 1
    return min(1500, input_tokens * 3 // 2 + 64)


def request(text):
    return {
        "messages": [
            {"role": "system", "content": PROMPT},
            {"role": "user", "content": f"<transcript>\n{text}\n</transcript>"},
        ],
        "temperature": 0,
        "max_tokens": max_tokens_for(text),
        "cache_prompt": True,
        "chat_template_kwargs": {"enable_thinking": False},
    }


def check(case, out):
    low = out.lower()
    missing = [m for m in case["must_contain"] if not any(a.lower() in low for a in m.split("|"))]
    present = [m for m in case["must_not"] if m.lower() in low]
    return not missing and not present, missing, present


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--server", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--device", choices=["gpu", "cpu"], default="gpu")
    ap.add_argument("--repeat", type=int, default=3)
    ap.add_argument("--prompt", choices=sorted(PROMPT_FILES), default="openwhispr",
                    help="which shipped prompt to use (the app uses openwhispr for the OpenWhispr model)")
    ap.add_argument("--spec", action="store_true",
                    help="start the server with --spec-type ngram-cache --spec-draft-n-max 32")
    ap.add_argument("--out")
    a = ap.parse_args()

    port = free_port()
    args = [a.server, "--model", a.model, "--host", "127.0.0.1", "--port", str(port),
            "--ctx-size", "4096", "--parallel", "1", "--no-webui", "--reasoning", "off",
            "--cache-ram", "64", "--jinja"]
    if a.spec:
        args += ["--spec-type", "ngram-cache", "--spec-draft-n-max", "32"]
    args += ["--n-gpu-layers", "99"] if a.device == "gpu" else ["--n-gpu-layers", "0", "--device", "none"]
    t0 = time.perf_counter()
    proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    try:
        while not healthy(port):
            if proc.poll() is not None:
                sys.exit(f"llama-server exited with {proc.returncode}")
            time.sleep(0.05)
        t_ready = time.perf_counter() - t0
        # The app's warm-up request: the system prompt with an empty transcript, one token.
        t1 = time.perf_counter()
        post(port, "/v1/chat/completions", {**request(""), "max_tokens": 1})
        t_warm = time.perf_counter() - t1
        print(f"server ready {t_ready:.2f} s, warm-up request {t_warm:.2f} s, cold total {t_ready + t_warm:.2f} s")
        print(f"server memory (working set) after load: {memory(proc.pid)}")

        results = []
        for case in CASES:
            times, toks = [], []
            out = ""
            for _ in range(a.repeat):
                t = time.perf_counter()
                d = post(port, "/v1/chat/completions", request(case["input"]))
                times.append(time.perf_counter() - t)
                toks.append(d["usage"]["completion_tokens"])
                msg = d["choices"][0]["message"]
                out = (msg.get("content") or "").strip()
                think = msg.get("reasoning_content")
            ok, missing, present = check(case, out)
            results.append({"id": case["id"], "kind": case["kind"], "ok": ok, "input": case["input"],
                            "output": out, "median_s": statistics.median(times), "tokens": toks[-1],
                            "missing": missing, "present": present, "reasoning": bool(think)})
            flag = "PASS" if ok else "FAIL"
            print(f"{flag} {case['id']:4} {statistics.median(times):5.2f}s {toks[-1]:3}tok | {out}")
            if not ok:
                print(f"      missing={missing} present={present}")

        kinds = {}
        for r in results:
            kinds.setdefault(r["kind"], []).append(r["ok"])
        summary = {k: f"{sum(v)}/{len(v)}" for k, v in kinds.items()}
        lat = [r["median_s"] for r in results]
        long_case = next(r for r in results if r["id"] == "p5")
        print(f"\npassed {sum(r['ok'] for r in results)}/{len(results)} {summary}")
        print(f"warm latency: median {statistics.median(lat):.2f} s, max {max(lat):.2f} s")
        short_case = next(r for r in results if r["id"] == "p4")
        print(f"short ({len(short_case['input'].split())} words, p4): {short_case['median_s']:.2f} s")
        print(f"server memory (working set) at the end: {memory(proc.pid)}")
        print(f"~40-token output (p5): {long_case['median_s']:.2f} s for {long_case['tokens']} tokens")
        print(f"any reasoning text returned: {any(r['reasoning'] for r in results)}")
        if a.out:
            json.dump({"ready_s": t_ready, "warmup_s": t_warm, "results": results}, open(a.out, "w"), indent=1)
    finally:
        proc.kill()
        proc.wait()


if __name__ == "__main__":
    main()
