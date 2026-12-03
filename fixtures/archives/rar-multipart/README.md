# Multi-part RAR fixtures (A45)

Synthetic test data, not a mod. RAR files cannot be created in test code (no
free RAR writer), so these small archives are kept here.

Content: `data.bin` (100 000 bytes from the LCG `x = x * 1103515245 + 12345
mod 2^31`, seed 12345, byte = `(x >> 16) & 0xff`; SHA-256
`d060a877edc4837c1b0a5cd174176fc6332d1b86e486d8bd2b30d13878653b47`) and
`readme.txt` (one line). Made with `rar a -m0 -v40k -ma5 -ep` (stored, 40 KiB
volumes), so `data.bin` spans all three volumes.

- `set.part1.rar` … `set.part3.rar`: new volume naming.
- `old.rar`, `old.r00`, `old.r01`: the same three volumes renamed to the old
  naming (RAR 7 no longer writes it).
