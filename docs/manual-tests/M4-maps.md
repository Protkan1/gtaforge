# M4 — owner test list (short)

Restart the app first. Archives under `<WORK_DIR>\m4\`. Game closed unless
a step says otherwise.

Verified automatically by Claude: detection of map packs (also with a car
inside), install unchanged into its own LML folder, removal with nothing
left, a failing write changing nothing, pack-name conflicts (two maps with
one name, a game pack name), the A35 exception (a car another mod reads
from is not merged), notes for map replacements / loose map files /
Menyoo files (synthetic packs); the eight installed cars still analyse the
same.

| # | Do | Expect |
|---|---|---|
| H1 | Drop the add-on map / props pack (type A) | One row "Harita paketi olarak tanındı"; open it: "kendi adıyla ayrı bir LML paketi olarak kurulur"; summary "1 harita paketi" |
| H2 | Install; Story Mode, go to the place | The place / props are there |
| H3 | Drop the MLO interior (type B), install; Story Mode, go inside | The interior loads; if it needs another pack, the label says which one |
| H4 | Drop the house / garage mod (type C) | Two parts in one row (script + map); install; in game the property and its script work |
| H5 | Garage → Tür: "Haritalar" | The map mods only, with a map icon when they have no picture |
| H6 | Garage → a map → "Geçici olarak devre dışı bırak"; Story Mode | The place is gone; "Etkinleştir" → back |
| H7 | Drop the map replacement (type F) and the Menyoo map (type E) | Nothing installable; open the row: the M5 / Menyoo explanation |
| H8 | Drop the two versions of the same place (if they share a pack name) | A pack-name conflict; the second one is skipped by default |

Write down for each map: name, did it load, anything odd (missing
collisions, flickering, a crash). For a map that does not load, keep the
archive: Claude will compare it with the A37 rules.
