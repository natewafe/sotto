# Sotto: install notes for students

Sotto is not signed with a paid certificate, so Windows warns you the first time.

1. Double-click the installer. If a blue "Windows protected your PC" window appears, click **More info**, then **Run anyway**.
2. Check the file is the right one: run `scripts\hash-installer.ps1 -Path <installer>` and compare the SHA-256 with the one published next to the download. If it differs, do not run it.
3. Sotto never asks you to sign in or make an account.
4. The first time you open it, it downloads a speech model once (hundreds of MB), so do it on good Wi-Fi.

_For whoever builds it:_ publish the installer's SHA-256 (printed at the end of `scripts\build-student.ps1`) together with the file.
