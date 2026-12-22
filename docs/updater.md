# Updates of GTAForge itself (plan, 2026-12-22)

Status: **on in release builds from 0.1.3** (owner, 2026-12-22). Local and
development builds hold no updater code.

## Behaviour

| Rule | How |
|---|---|
| Check at every start | One request for `latest.json`, 10 s limit |
| Install only when the user agrees | Banner "GTAForge X çıktı" with "Güncelle" and "Sonra" ("Sonra" lasts until the next start) |
| No internet: say nothing | Any error of the check is only written to the log |
| Not while the game runs | Same check as every install (`E_GAME_RUNNING`), before the download and again before the installer starts |
| Not during an install or any other work | Every command holds `AppState::work` for reading; the update needs it for writing and does not wait (`E_APP_UPDATE_BUSY`). While it holds it, no new work starts. The banner is hidden during an analysis or install |
| Only our own releases | The plugin checks the signature of the installer with the public key in the app; `requireSignedVersion` also binds the version number, so an old release cannot be passed off as new |

Code: `apps/desktop/src-tauri/src/app_update.rs`, `AppUpdateBanner.tsx`.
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
   wrong key stops the build here.
4. The tag's **draft** release gets the installer and `latest.json`. Nobody
   is offered it yet.
5. When the owner **publishes** the release, `update-channel.yml` copies
   `latest.json` to the branch `updates`, which holds only that file. The app
   reads
   `https://raw.githubusercontent.com/Protkan1/gtaforge/updates/latest.json`.
   GitHub's `releases/latest` is not used, because it skips pre-releases and
   the test releases are pre-releases. An older version never replaces a
   newer one there. If the run fails: Actions → Update channel → Run
   workflow, with the tag.

Every published `v*` release is offered to everybody, so do not publish a
build that only some people should get.

## Limits

- Copies up to v0.1.2-test have no updater: their users install 0.1.3 by
  hand, once.
- Only NSIS copies (`-setup.exe`) update themselves; releases carry no MSI.
- Windows may still warn about the installer until it has a code signature
  (SignPath); the updater's signature is a separate thing.

## Checks

- `app_update::tests::a_signed_build_is_accepted` (ignored, needs a signed
  build from CI in `GTAFORGE_SIGNED_BUILD`): the updater library accepts the
  build and refuses it under another version number.
- Open: a real update from 0.1.3 to the next version, also offline, with the
  game running and during an install.
