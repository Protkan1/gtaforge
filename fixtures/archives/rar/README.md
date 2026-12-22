# RAR fixtures (release-blockers 41)

Synthetic test data, not a mod. Made with `rar a -ma5` from made-up files:
`a.bin` and `sub/b.bin` (the same 3000 bytes of the LCG described in
`../rar-multipart/README.md`) and `readme.txt` (one repeated line).

- `copies.rar`: `-oi:0`, so `sub/b.bin` is stored as a reference to `a.bin`.
- `solid.rar`: `-s`, a RAR 5 solid archive.
- `password.rar`: `-p`, encrypted data (password `test`).
- `password-names.rar`: `-hp`, encrypted headers (password `test`).
- `junction.rar`: `-ol`, holds a junction to `C:\Games\target` (does not exist).

RAR 4 cases (cut off, missing volumes, unsafe names, solid flag) are built
in the tests from stored entries.
