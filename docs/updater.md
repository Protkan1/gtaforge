# Updates of GTAForge itself (plan, 2026-12-22)

Status: **on in release builds from 0.1.3** (owner, 2026-12-22). Local and
development builds hold no updater code.

## Behaviour

| Rule | How |
|---|---|
| Check at every start (0.1.5: only while "Otomatik güncelleme" is on, the default) | One request for `latest.json`, 10 s limit. Switched off, the backend refuses the automatic question, so nothing goes online by itself |
| Download in the background | The installer is kept whole in memory, its signature is checked, then it is written to `cache/app-update` in the app data (temp file, rename). A cut-off download leaves nothing. A kept file is checked again every time it is read; it goes once the app is up to date |
| Install only when the user agrees | A window with the version, what is new, "Güncelle ve yeniden başlat" and "Sonra". "Sonra" lasts until the next start; a dot on "Ayarlar" and a button there remain |
| Never in the way | The window waits while mods are analysed, reviewed or installed, during any other change, the first-run guide, the "Oyun açılmıyor" helper, or while any window or menu is open |
| No answer: say nothing at the start | It is only written to the log. The button "Güncellemeleri denetle" in the settings says "Güncelsin", "Yeni sürüm var", "İnternete ulaşılamadı" or "Güncelleme alınamadı" |
| Not while the game runs | Same check as every install (`E_GAME_RUNNING`), before the installer starts |
| Installer window | `apps/desktop/src-tauri/installer/hooks.nsh`: during an update only the progress, no buttons, in the language of the app (`/LANGUAGE=1055` or `1033`, passed since 0.1.5; the update from 0.1.4 uses the language of the last installation). A first installation takes the language of Windows, English when it is neither Turkish nor English, without asking |
| Not during an install or any other work | Every command holds `AppState::work` for reading; the update needs it for writing and does not wait (`E_APP_UPDATE_BUSY`). While it holds it, no new work starts. |
| Only our own releases | The plugin checks the signature of the installer with the public key in the app; `requireSignedVersion` also binds the version number, so an old release cannot be passed off as new |

Code: `apps/desktop/src-tauri/src/app_update.rs`, `store/appUpdate.ts`,
`AppUpdateDialog.tsx`, `AppUpdateCard.tsx`.
Library: `tauri-plugin-updater` (MIT OR Apache-2.0), optional, behind the
cargo feature `updater`. Address and public key: `tauri.release.conf.json`.
Builds without them answer "nothing new" without going online.

## The key

The private key signs every update. Whoever has it can send software to every
user, and if it is lost, installed copies can never be updated again. It is
made and kept by the owner only: never in the repo, a chat, a log or an issue.

### Owner's steps (done 2026-12-22)

1. In your own terminal, in `apps/desktop`, with a path **outside** the repo:
   `npx tauri signer generate -w <KEY_DIR>\gtaforge.key`. Choose a strong
   password. It writes `gtaforge.key` (secret) and `gtaforge.key.pub`.
2. Keep `gtaforge.key` and the password in two safe places (for example a
   password manager and an offline USB stick).
3. On GitHub: Settings → Secrets and variables → Actions → New repository
   secret, twice: `TAURI_SIGNING_PRIVATE_KEY` (content of `gtaforge.key`) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Give Claude only the content of `gtaforge.key.pub`; it is public.

## How a release reaches users

1. A `v*` tag (or a manual run, for a trial) builds with
   `--features updater --config src-tauri/tauri.release.conf.json`.
2. A separate CI step signs the installer. Only this step gets the key, so
   npm packages and build scripts never see it.
3. `apps/desktop/scripts/release-manifest.mjs` checks the signature with the
   public key in the app (key, file, version) and writes `latest.json`. A
   wrong key stops the build here, and so does a version without short news
   in both languages in `data/whats-new.json`. The news are not signed: the
   app shows at most 6 lines of 200 characters, as plain text.
4. The tag's **draft** release gets the installer and `latest.json`. Nobody
   is offered it yet.
5. When the owner **publishes** the release, `update-channel.yml` copies its
   `latest.json` to `latest-test.json` on the branch `updates`. Only PCs with
   the environment variable `GTAFORGE_UPDATE_CHANNEL=test` read that file.
6. After the owner has tried the update: Actions → Update channel → Run
   workflow, with the tag and **everybody**. Now
   `https://raw.githubusercontent.com/Protkan1/gtaforge/updates/latest.json`
   names the new version and every copy is offered it. GitHub caches that
   address for a few minutes. An older version never replaces a newer one.

GitHub's `releases/latest` is not used: it skips pre-releases, and the test
releases are pre-releases.

## Limits

- Copies up to v0.1.2-test have no updater: their users install 0.1.3 by
  hand, once.
- Only NSIS copies (`-setup.exe`) update themselves; releases carry no MSI.
- Windows may still warn about the installer until it has a code signature
  (SignPath); the updater's signature is a separate thing.

## Checks

- `tests/signed_update.rs` in `src-tauri` (ignored, needs a signed
  build from CI in `GTAFORGE_SIGNED_BUILD`): the updater library accepts the
  build and refuses it under another version number.
- `upgrade-test.yml` (by hand, before every release; needs the CI run id of
  the new installer): installs the previous release on a throw-away machine,
  fills it with a made-up game, mod, pack list and settings, installs the new
  one over it in three ways (over it, uninstall first, as the updater does)
  and compares app data, database and what the app shows; then removes the
  old mod with the new version.

## Test plan: 0.1.3 → 0.1.4 (owner's PC first)

**Passed on the owner's PC, 2026-12-22:** steps 0 to 6. Restarting the app was
enough, signing out of Windows was not needed. Refused while the game ran;
all 100 mods kept, the disabled one stayed disabled. Step 7 waits for the
owner's word.

The published v0.1.3-test does **not** know the test channel (it was written
after it), so it only reads `latest.json`, like everybody else. The owner's PC
therefore first gets a CI build of 0.1.3 that has the channel; the updater
library, the key and the installer way are the same, only the address differs.

Before it: the upgrade test above is green for 0.1.4, the owner has approved
publishing. The other PCs see nothing until step 7.

| # | Step | Expected |
|---|---|---|
| 0 | Owner's PC: install the 0.1.3 channel build from Actions (artifact `installers`) over 0.1.3, "do not uninstall" | Mods and settings stay |
| 1 | Owner's PC, once, in PowerShell: `setx GTAFORGE_UPDATE_CHANNEL test`; sign out of Windows and in again | Only this PC reads the test channel |
| 2 | v0.1.4 is published as a pre-release. Note the number of mods in the Garage and the packs, then start GTAForge | Banner "GTAForge 0.1.4 çıktı"; nothing installs by itself |
| 3 | Start the game, press "Güncelle" | "Oyun çalışıyor… Önce oyunu kapat"; nothing downloaded or closed |
| 4 | Game closed, internet off, start GTAForge | No banner, no error, the app works |
| 5 | Internet on, start GTAForge, press "Güncelle" | Download, the app closes, a progress bar, 0.1.4 opens (Hakkında shows 0.1.4) |
| 6 | Garage, Packs, Settings, then one mod off and on, then start the game | Same mods, packs and settings as in step 2; the game runs |
| 7 | All good: Claude offers it to everybody, on the owner's word | Another PC with the published 0.1.3 gets the banner and updates |

If step 5 or 6 fails: step 7 is not done, nobody else is affected; 0.1.3 can
be installed by hand over it (mods are kept).
