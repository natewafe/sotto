# Privacy: what Sotto keeps and what it sends

Short version: **your voice and your words never leave your computer.** Sotto
turns speech into text on your own machine. The only things it downloads are
the programs' own files (speech model, optional cleanup model, updates), and
each one is checked before use.

This page describes the public build (the one on the Releases page).
File and line references point at the source code, so anyone can check.

## What stays on your computer

Everything below lives in Sotto's own folder:
`%APPDATA%\com.nathan.sotto` on Windows,
`~/Library/Application Support/com.nathan.sotto` on macOS
(or the `Data` folder next to `sotto.exe` in portable mode).

| What                                 | Where                                                | How long                                                              |
| ------------------------------------ | ---------------------------------------------------- | --------------------------------------------------------------------- |
| Audio while you hold the key         | memory only                                          | gone when the text is ready                                           |
| Audio of a dictation that **failed** | `recordings/`                                        | until the entry has text or is deleted; used only for "Re-transcribe" |
| Text of past dictations (History)    | `history.db`                                         | two weeks by default; change it or delete entries in History          |
| Settings                             | `settings_store.json`                                | until you uninstall. The public build stores no passwords or API keys |
| Speech and cleanup models            | `models/`, `ai_cleanup/`, and the Hugging Face cache | until you delete them                                                 |
| Logs                                 | `logs/`                                              | at most about 1 MB: one current file and one older one                |

**Logs never contain what you said.** Release builds replace dictated text with
`[REDACTED]` (`src-tauri/src/utils.rs:17`); logs record timings, model names
and errors. The public build logs at "Info" level.

**Clipboard.** To type the text into the app you're using, Sotto puts it on the
clipboard, presses paste, then puts back what was there before
(`src-tauri/src/clipboard.rs`, `paste_via_clipboard`). On Windows the text is
marked so that clipboard history (Win+V) and cloud clipboard ("sync across
devices") skip it. If you choose "copy to clipboard" as the output instead of
pasting, the text stays on the clipboard like anything you copy yourself.

**AI cleanup** runs a small language model on your computer
(`llama-server`, started by Sotto). It listens only on `127.0.0.1`, which
other computers can't reach (`src-tauri/src/managers/llm_server.rs:176`), and
it needs a random key that changes every time it starts, so other programs and
web pages on your computer can't use it either.

## Every network connection Sotto makes

Sotto has no accounts, no analytics and no tracking. These are all of its
connections:

1. **Speech model download** (during setup, or when you pick another model),
   from Hugging Face over HTTPS, at a fixed version
   (`src-tauri/src/managers/model.rs:2069`). If Hugging Face fails, the same
   file comes from `https://blob.handy.computer`
   (`src-tauri/src/catalog/mod.rs:36`, `src-tauri/src/managers/model.rs:2279`).
   Either way the file's SHA-256 must match the one built into Sotto before it
   is used; a file that doesn't match is deleted.
2. **Language detector download**, the same way, only if a model needs it
   (`src-tauri/src/managers/model.rs:1998`).
3. **AI cleanup model download**, only if you turn AI cleanup on: OpenWhispr
   Text Edit from Hugging Face, at a fixed version, checked against its SHA-256
   (`src-tauri/src/managers/llm_server.rs:72`, download at
   `src-tauri/src/managers/llm_server.rs:1210`).
4. **Prompt mode model download**, only if you choose Prompt mode and agree:
   Qwen3.5 2B (1.28 GB, Apache-2.0) from `huggingface.co/unsloth`, at a fixed
   version, checked against its SHA-256 (`src-tauri/src/managers/llm_server.rs:79`).
5. **Update check**: Sotto asks GitHub whether a newer version exists, and
   downloads it only when you press Update now. Updates must carry Sotto's
   signature or they are refused (`src/stores/updateStore.ts:74`, checked by
   Tauri's updater against the key in `src-tauri/tauri.student.conf.json`).
   You can turn update checks off in About > Updates.
6. **Links you click** open in your web browser, not in Sotto: the licence and
   source pages on GitHub (`src/components/settings/about/StudentAbout.tsx:18`)
   and the cleanup model's page on Hugging Face (`src/lib/aiCleanup.ts:38`).

What these requests reveal: like any download, the server sees your IP address
and which file you asked for. Sotto sends nothing about you or your dictation.

The connections to `127.0.0.1` (Sotto talking to its own cleanup server) stay
inside your computer.

## The developer build

The developer build (not the one on the Releases page) can also send text to a
cloud AI service of your choice for "post-processing", only if you set one up
with your own API key (`src-tauri/src/llm_client.rs:261`). The public build
removes those services.

## Deleting everything

Uninstall Sotto, then delete the folder named above. Models downloaded through
Hugging Face may also be in `%USERPROFILE%\.cache\huggingface` (Windows) or
`~/.cache/huggingface` (macOS).
