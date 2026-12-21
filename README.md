# Sotto

Private, on-device dictation for Windows. Hold a key, talk, and your words appear as text in whatever app you are using. Optional AI cleanup tidies up the text. Everything runs on your own computer. There are no accounts and no sign-in, and your voice is not sent anywhere.

> **Based on [Handy](https://github.com/cjpais/Handy) by CJ Pais (MIT).** Sotto is a separate fork with its own name and icon. It is not affiliated with or endorsed by Handy or its author.

**Status:** made for a class, Windows only, no support promised. Bug reports may go unanswered.

## Download

Get the latest installer from the **[Releases page](https://github.com/natewafe/sotto/releases)**. Download the `.exe` and the SHA-256 shown next to it. To check the file, run `scripts\hash-installer.ps1 -Path <installer>` and compare the two.

### Windows will warn you

Sotto is not signed with a paid certificate, so Windows shows a blue **"Windows protected your PC"** box the first time.

1. Click **More info**.
2. Click **Run anyway**.

**Smart App Control:** some Windows 11 laptops have Smart App Control turned on. It blocks unsigned programs and has **no** "Run anyway" button. If that happens you can turn it off in _Windows Security → App & browser control → Smart App Control_. Windows will not let you turn it back on later without reinstalling Windows, so only do this if you are sure.

## What it does

- Hold the talk key, speak, let go. The text is typed where your cursor is.
- Speech to text runs locally with an open-source model.
- Optional AI cleanup (removes "um", fixes punctuation) runs locally too.
- The installer on the Releases page is built in "class mode": no cloud AI providers, no recordings kept in History, no update checks. A normal source build (`bun run tauri build`) keeps those extras, including the option to add your own cloud AI provider.
- A History tab keeps your text. It is stored on your computer only.
- The only internet use is the one-time model download (and the AI cleanup model, if you turn that on).

## Models and their licences

Models are **not** inside the installer. They download the first time you need them.

- **NVIDIA Parakeet TDT 0.6B v3** (speech to text, recommended): CC-BY-4.0. Credit: NVIDIA.
- **Other speech models in the picker:** each has its own licence, shown in the app and listed in `src-tauri/student/THIRD-PARTY-NOTICES.txt`. Some are non-commercial.
- **Silero VAD** (detects when you are speaking, bundled): MIT.
- **OpenWhispr Text Edit 0.8B** (AI cleanup): **AGPL-3.0, non-commercial use** (personal, school, research). It is downloaded from [OpenWhispr's Hugging Face page](https://huggingface.co/OpenWhispr/openwhispr-text-edit-0.8b-GGUF) the first time you turn AI cleanup on. Sotto does not host or bundle it.

Speech models are fetched from Handy's model hosting (`blob.handy.computer` and `huggingface.co/handy-computer`), which CJ Pais runs. Thank you to him for that.

Full credits and licence texts: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (AI cleanup parts) and the app's **About → Show licences** (everything).

## Build it yourself

See **[BUILD.md](BUILD.md)**. To make the Windows installer: `powershell -ExecutionPolicy Bypass -File scripts\build-student.ps1`.

## Licence

MIT. Copyright (c) 2025 CJ Pais and (c) 2026 Nathan (Sotto modifications). See [LICENSE](LICENSE). Handy's name and logo are not part of that licence and are not used here.
