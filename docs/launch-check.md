# "Oyun açılmıyor" helper (Doctor)

Owner request, 2026-12-22. Finds which group of tools keeps the game from
starting, by turning groups off one after another. Core:
`gtaforge-core::launch_check`; commands: `src-tauri/src/launch_check.rs`.

## What the user sees

1. "Oyun açılmıyor" on the Doctor page, then "Başla". The game must be closed.
2. GTAForge turns a group off and asks: "Oyunu aç. Açıldı mı?"
3. **Hayır**: the next group is turned off **as well** (the earlier ones stay
   off, so two faults at once are found too).
   **Evet**: the group turned off last is named, with its files.
4. After the answer that ends it, "Vazgeç", or a closed program, everything is
   put back.

## Groups, in this order

| Group | Turned off by taking away |
|---|---|
| ScriptHookVDotNet | `ScriptHookVDotNet*.asi` in the game folder |
| Other ASI plugins | the other `.asi` files in the game folder, `scripts/` and `plugins/` |
| Add-on cars | `install.xml` of the car packs GTAForge installed, then Heap Adjuster and Packfile Limit Adjuster |
| LML | `version.dll` and `vfs.dll`; with it maps, characters and the gameconfig |

- Heap Adjuster and Packfile Limit Adjuster go together with the cars: many
  cars do not load without them (T8), which would look like a new fault. When
  no car pack is installed they are ordinary ASI plugins.
- A pack is turned off by its small `install.xml` alone; its big files are not
  copied. LML loads a folder through its `install.xml` (A148).
- A group with nothing in it is skipped.
- When the game does not start with all groups off, the answer is "the cause
  is not in these groups".
- The result names a group, not a proof: a start that fails only sometimes can
  mislead. The text says so.

## Safety

- Every step is a journal transaction of kind `launch-check`: the files are in
  the backups before they leave the game folder. Nothing is deleted.
- **The journal is the record.** Whatever `launch-check` transaction is
  committed and not reverted is still to be put back, whoever forgot it. So a
  crash between two writes cannot lose a step.
- LML rewrites `lml/mods.xml` when folders come and go. The car step saves it,
  and putting back restores it.
- Put back: when the check ends; when the window closes; at the next start; each
  only while the game is closed. If the game is running, the page says that it
  waits and tries again every few seconds.
- While a step is open the journal refuses every other change
  (`E_LAUNCH_CHECK`), and the backup clean-up is refused, so nothing is
  installed into a half-disabled game.
- Refused while the game is running, like every write.
