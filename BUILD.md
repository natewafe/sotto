# Build instructions

How to build Sotto from source. Sotto's installer is for **Windows**. The code is still cross-platform (it comes from [Handy](https://github.com/cjpais/Handy)), but macOS and Linux builds are not tested or supported here.

## What you need (Windows)

- [Rust](https://rustup.rs/) (latest stable)
- [Bun](https://bun.sh/)
- [CMake](https://cmake.org/download/) on `PATH` (`winget install Kitware.CMake`)
- Microsoft C++ Build Tools: Visual Studio 2022 (or Build Tools) with the "Desktop development with C++" workload
- The [Vulkan SDK](https://vulkan.lunarg.com/sdk/home) (`winget install KhronosGroup.VulkanSDK`). Open a new terminal afterwards so `VULKAN_SDK` is set.
- [Tauri prerequisites](https://tauri.app/start/prerequisites/) (WebView2 is already on Windows 10/11)

Keep the build folder path **short** (for example `C:\sotto-target`). Windows paths over 260 characters break the native build. Set `CARGO_TARGET_DIR` to a short folder if your checkout is deep.

## Get the code and install packages

```powershell
git clone https://github.com/natewafe/sotto.git
cd sotto
bun install
```

The Silero voice-detector model is already in the repo (`src-tauri/resources/models/`). Speech models are downloaded by the app the first time you use it.

## Run it while developing

```powershell
bun run tauri dev
```

## Build the student installer (what the Releases page ships)

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-student.ps1
```

This builds the "class mode" installer (NSIS, per-user, unsigned): app name **Sotto**, app id `com.nathan.sotto`, no cloud AI providers, no kept recordings, and signed update checks against this repository's GitHub releases (see `docs/privacy.md`). It checks the tools, builds into `%TEMP%\sotto-target` (or the folder in `CARGO_TARGET_DIR`), checks the installer holds the needed DLLs and none of Handy's picture files, then prints the installer path, size and SHA-256. The student settings are turned on for that script only and put back afterwards. It fetches `llama-server` (pinned, SHA-256 checked) with `scripts\fetch-llama-server.ps1` if it is missing; that is the program that runs AI cleanup on your computer. For local AI cleanup in a normal build, run that script once too.

## Build the normal (full) app

```powershell
bun run tauri build --no-bundle
```

Output: `src-tauri\target\release\sotto.exe` (or `<CARGO_TARGET_DIR>\release\sotto.exe`). Use `bun run tauri build` (without `--no-bundle`) to also make an installer; it is unsigned.

Do **not** set `SOTTO_STUDENT_EDITION` or `VITE_STUDENT_EDITION` by hand. The build refuses to compile the student edition with the normal app id, so a normal build can never delete your own recordings by accident. Use the script.

### Why the normal build keeps the id `com.pais.handy`

The app is called Sotto everywhere you can see, but its internal app id is still Handy's old one, `com.pais.handy`. That id names the folder with your settings, history, recordings and downloaded models, and the single-instance lock. Changing it would leave an existing user's data behind. The student edition has its own id (`com.nathan.sotto`) so it never touches the normal app's data. If you are starting fresh and do not care, you can change `identifier` in `src-tauri/tauri.conf.json`.

If you used to run Handy from this folder, Sotto removes the old "Handy" start-at-login entry (only if it pointed at this same folder) and writes a "Sotto" one, so you do not get two.

## Checks before committing

```powershell
bun run lint
bunx tsc --noEmit
bun run format:check
bun run test:edition ; bun run test:student ; bun run test:about
cd src-tauri
cargo test
$env:SOTTO_TEST_BUILD='1'; $env:SOTTO_STUDENT_EDITION='1'; cargo test   # student edition's tests
```

(Clear `SOTTO_TEST_BUILD` and `SOTTO_STUDENT_EDITION` afterwards.)

## Troubleshooting

### Windows build fails with path-limit errors (`MSB3491` / `FTK1011` / `MSB6003`)

Windows' 260-character path limit. The native build works around it with a short junction under `%LOCALAPPDATA%\tcs`. If junction creation is blocked, use a short target folder:

```powershell
$env:CARGO_TARGET_DIR = "C:\sotto-target"
```

### `tauri build` stops at bundling with `program not found`

That was a code-signing step in upstream's config. Sotto's config has no signing command, so it should not happen. If you add one, make sure the tool exists, or use `--no-bundle`.

### macOS and Linux

Not supported here. If you try anyway, start from [Handy's build guide](https://github.com/cjpais/Handy/blob/main/BUILD.md) for the system packages, and expect to fix things.
