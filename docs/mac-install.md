# Installing Sotto on a Mac

Sotto for Mac is **not yet notarized by Apple**. Apple charges US$99 a year for the
account that can do that (see the last section). Until then macOS shows a warning the
first time you open Sotto, and you must say "yes, I trust this" once. This page has the
exact clicks, what the odd messages mean, and what changes once the account exists.

Which file: **Apple Silicon** (M1, M2, M3, M4 and newer) and **Intel** Macs have a
separate download. Apple menu > About This Mac shows "Chip: Apple M…" or "Processor: Intel…".

## First open (macOS 15 Sequoia and newer, also 13 and 14)

1. Open the `.dmg`, drag **Sotto** onto **Applications**.
2. Open Sotto from Applications. macOS says it could not verify Sotto is free of malware.
   Click **Done** (do not click Move to Trash).
3. Apple menu > **System Settings** > **Privacy & Security**. Scroll down to **Security**.
4. Next to "Sotto was blocked to protect your Mac" click **Open Anyway**. (The button
   stays for about an hour after the failed attempt. If it is gone, open Sotto again.)
5. Type your Mac login password (or use Touch ID), click **OK**, then **Open**.

You do this once. After that Sotto opens by double-click.

The old trick of right-clicking the app and choosing Open no longer works on macOS 15
Sequoia and newer; Apple removed it. On macOS 13 and 14 it still works as a shortcut.

Sources:

- Apple, "Open a Mac app from an unidentified developer":
  https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unidentified-developer-mh40616/mac
- AppleInsider on the removed Control-click override:
  https://appleinsider.com/articles/24/08/06/apple-removes-control-click-option-for-skipping-gatekeeper-in-macos-sequoia

## "Sotto is damaged and can't be opened"

This message does **not** mean the download is corrupted. macOS says it when a file from
the internet carries its "downloaded" flag and has no Apple approval. Do this once in
Terminal (copy the whole line):

```
xattr -dr com.apple.quarantine /Applications/Sotto.app
```

Then open Sotto again. If you want to be sure the download is intact first, compare its
SHA-256 with the one on the release page: `shasum -a 256 ~/Downloads/Sotto*.dmg`.

## Permissions: Microphone and Accessibility

Sotto asks for two permissions, on its own setup screen, in plain words:

- **Microphone**: to hear you. Audio stays on the Mac.
- **Accessibility**: to type the text where your cursor is and to notice your talk key
  in every app.

Each has a button, a link "Open System Settings", and a tick that appears by itself.
If Sotto is not in the Accessibility list, click **+**, pick Sotto in Applications and
switch it on.

### After an update, Accessibility may need switching on again

Without an Apple Developer ID, every build of Sotto has a different "fingerprint", and
macOS ties each permission to that fingerprint. So after updating, the old tick can stay
on in System Settings while macOS treats it as a different app. Sotto notices (the
setup screen comes back, or the notice "Allow Sotto to Type" appears and your text is put
on the clipboard so nothing is lost). The fix:

1. System Settings > Privacy & Security > **Accessibility**.
2. Select Sotto, click **−** (remove), then **+** and add Sotto again, switch it on.
3. Quit Sotto from its menu bar icon and open it again.

Or reset it in Terminal and allow again when asked:
`tccutil reset Accessibility com.nathan.sotto` (and `tccutil reset Microphone com.nathan.sotto`).

With a Developer ID this stops: the fingerprint is then tied to the developer and the
app's name, not to one build, so permissions survive updates.

## The talk key

The default is **Option + Space** (hold to talk, tap to toggle). It avoids the two
system keys that would collide: Spotlight (Cmd + Space) and switching input language
(Control + Space). If you use Alfred or Raycast with Option + Space, change Sotto's
key in Settings.

## What changes with an Apple Developer ID

Cost: **US$99 per year** (Apple Developer Program). Only the account holder can buy it.
A free Apple account cannot notarize.
https://developer.apple.com/programs/

What it gives: no warnings on first open, no "damaged" messages, permissions kept across
updates.

Steps, all in the release workflow (`release.yml`), nothing in the app code:

1. In the Apple Developer site create a **Developer ID Application** certificate; export
   it from Keychain Access as a `.p12` with a password.
2. Create an **app-specific password** for the Apple ID, and note the **Team ID**.
3. Add GitHub repository secrets (Settings > Secrets and variables > Actions):

   | Secret                       | What                                                            |
   | ---------------------------- | --------------------------------------------------------------- |
   | `APPLE_CERTIFICATE`          | the `.p12` file, base64 (`base64 -i cert.p12`)                  |
   | `APPLE_CERTIFICATE_PASSWORD` | the password set when exporting                                 |
   | `KEYCHAIN_PASSWORD`          | any random string (used for a temporary keychain on the runner) |
   | `APPLE_ID`                   | the Apple ID email                                              |
   | `APPLE_PASSWORD`             | the app-specific password                                       |
   | `APPLE_TEAM_ID`              | the 10-character Team ID                                        |

   (Instead of the three `APPLE_ID` ones, an App Store Connect API key works:
   `APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH`.)

4. In the workflow, import the certificate into a temporary keychain (upstream Handy's
   `build.yml` has the exact steps, "import Apple Developer Certificate") and set
   `APPLE_SIGNING_IDENTITY` to the identity it prints, for example
   `Developer ID Application: Name (TEAMID)`. `scripts/build-student.sh` then signs
   `llama-server` and its libraries with the same identity (hardened runtime, timestamp),
   which notarization requires, and Tauri signs and notarizes the app.
5. In `src-tauri/tauri.student.macos.conf.json`, `signingIdentity` is `"-"` (ad-hoc).
   Tauri uses the `APPLE_SIGNING_IDENTITY` environment variable over it, so the file
   needs no change; to be explicit set it there instead.
6. Check a build: `spctl -a -vv Sotto.app` should say `accepted, source=Notarized Developer ID`.

Source: Tauri, "macOS Code Signing": https://v2.tauri.app/distribute/sign/macos/
Note from that page: ad-hoc signing (`"-"`) lets the app run on Apple Silicon but does not
stop macOS asking users to allow it in Privacy & Security.
