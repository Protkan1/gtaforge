# Updates of GTAForge itself (plan, 2026-12-22)

Status: **prepared and switched off.** Release builds hold no updater code
until the owner has a signing key and turns it on (before 0.9.0-beta).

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
cargo feature `updater`. Builds without the feature answer "nothing new"
without going online.

## The key

The private key signs every update. Whoever has it can send software to every
user, and if it is lost, installed copies can never be updated again. It is
made and kept by the owner only: never in the repo, a chat, a log or an issue.

### Owner's steps

1. In your own terminal, in `apps/desktop`, with a path **outside** the repo:
   `npx tauri signer generate -w <KEY_DIR>\gtaforge.key`. Choose a strong
   password. It writes `gtaforge.key` (secret) and `gtaforge.key.pub`.
2. Keep `gtaforge.key` and the password in two safe places (for example a
   password manager and an offline USB stick).
3. On GitHub: Settings → Secrets and variables → Actions → New repository
   secret, twice: `TAURI_SIGNING_PRIVATE_KEY` (content of `gtaforge.key`) and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
4. Give Claude only the content of `gtaforge.key.pub`; it is public.

## Turning it on (after the owner's steps)

1. `tauri.conf.json`: `bundle.createUpdaterArtifacts: true` and
   `plugins.updater` with `pubkey`, `requireSignedVersion: true` and the
   endpoint
   `https://github.com/Protkan1/gtaforge/releases/latest/download/latest.json`.
2. CI, installer job of a tag only: build with `--features updater` and the
   two secrets; write `latest.json` (version, notes, installer address,
   signature) and attach it with the installer.
3. Test with two versions on a machine without the game, then: offline, game
   running, install running, a changed installer (must be refused).

## To decide then

- `releases/latest` on GitHub skips pre-releases, and the test releases are
  marked as such. Either the beta releases are published as normal releases,
  or a fixed address is used.
- Copies up to v0.1.2-test have no updater: their users download the first
  version with it by hand, once.
- Windows may still warn about the installer until it has a code signature
  (SignPath); the updater's signature is a separate thing.
