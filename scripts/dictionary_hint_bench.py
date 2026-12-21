"""Does telling the cleanup model the user's spellings help? (night/dict measurement)

Usage: python -I scripts/dictionary_hint_bench.py --server <llama-server.exe> --model <openwhispr .gguf>

Runs each sentence through the cleanup prompt twice: plain, and with the dictionary words
added the way OpenWhispr's model was trained to read them (see
local_cleanup::openwhispr_prompt_with_dictionary). It counts how often the right spelling
comes out. The dictionary itself (exact "sounds like" forms) is a separate, deterministic step.
"""
import argparse, json, os, socket, subprocess, sys, time, urllib.request, urllib.error

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = open(os.path.join(ROOT, "src-tauri", "src", "local_cleanup_openwhispr_prompt.txt"), encoding="utf-8").read().strip()
SUFFIX = "\n\nCustom Dictionary (use these exact spellings when they appear in the text): "
# (what the speech model wrote, words in the user's dictionary, spellings that must appear)
CASES = [
    ("i asked claud to review my code", ["Claude"], ["Claude"]),
    ("we deploy on versel and super base", ["Vercel", "Supabase"], ["Vercel", "Supabase"]),
    ("send it to anthropick support", ["Anthropic"], ["Anthropic"]),
    ("the tory app is written in rust", ["Tauri"], ["Tauri"]),
    ("ask chat gpt and open ai about it", ["ChatGPT", "OpenAI"], ["ChatGPT", "OpenAI"]),
    ("can you ask shavon to call me back", ["Siobhan"], ["Siobhan"]),
    ("my friend zoey sent it over", ["Zoë"], ["Zoë"]),
    ("we use post gres and cooper netties", ["PostgreSQL", "Kubernetes"], ["PostgreSQL", "Kubernetes"]),
    ("open the clawed code terminal", ["Claude Code"], ["Claude Code"]),
    ("i pushed it to get hub this morning", ["GitHub"], ["GitHub"]),
    ("tell nwosu that the meeting moved", ["Nwosu"], ["Nwosu"]),
    ("the new gpt five release is fast", ["GPT-5"], ["GPT-5"]),
]

def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0)); return s.getsockname()[1]

def post(port, body):
    req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", data=json.dumps(body).encode(), headers={"content-type": "application/json"})
    with urllib.request.urlopen(req, timeout=120) as r:
        return json.loads(r.read())

def healthy(port):
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=0.25) as r: return r.status == 200
    except (urllib.error.URLError, OSError, TimeoutError): return False

def ask(port, system, text):
    body = {"messages": [{"role": "system", "content": system}, {"role": "user", "content": f"<transcript>\n{text}\n</transcript>"}],
            "temperature": 0, "max_tokens": 200, "cache_prompt": True, "chat_template_kwargs": {"enable_thinking": False}}
    return post(port, body)["choices"][0]["message"]["content"].strip()

def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--server", required=True); ap.add_argument("--model", required=True)
    a = ap.parse_args(); port = free_port()
    proc = subprocess.Popen([a.server, "--model", a.model, "--host", "127.0.0.1", "--port", str(port), "--ctx-size", "4096", "--parallel", "1", "--no-webui", "--reasoning", "off", "--jinja", "--n-gpu-layers", "99"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    try:
        while not healthy(port):
            if proc.poll() is not None: sys.exit("server exited")
            time.sleep(0.1)
        plain = hint = total = 0
        for text, words, must in CASES:
            p = ask(port, BASE, text); h = ask(port, BASE + SUFFIX + ", ".join(words), text)
            okp = all(m in p for m in must); okh = all(m in h for m in must)
            plain += okp; hint += okh; total += 1
            print(f"{'ok ' if okp else 'bad'} plain | {'ok ' if okh else 'bad'} hint | {text!r} -> plain {p!r} | hint {h!r}")
        print(f"\nright spelling out of {total}: without the dictionary hint {plain}, with it {hint}")
    finally:
        proc.kill(); proc.wait()

if __name__ == "__main__":
    main()
