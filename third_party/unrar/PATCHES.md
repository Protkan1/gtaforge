# Changes to unrar 0.5.8

Source: crates.io `unrar` 0.5.8 (MIT OR Apache-2.0,
https://github.com/muja/unrar.rs), copied 2026-12-05. Examples, tests and
test data removed; `Cargo.toml` reduced to the library. Licences unchanged
(`LICENSE-MIT`, `LICENSE-APACHE`).

## 1. Volume-change callback read past its buffer

`src/open_archive.rs`, `Internal::callback`, `UCM_CHANGEVOLUMEW`: the name
was read with `WideCString::from_ptr_truncate(p1, 2048)`. widestring 1.x
copies all 2048 elements before it looks for the nul. On `RAR_VOL_NOTIFY`
the UnRAR library passes `NextName.data()` of a `std::wstring` sized to the
name (`volume.cpp`), so the copy read up to 4 KiB past the allocation. When
that memory was not mapped the process crashed with an access violation;
this happened with every multi-part archive, more often when other threads
were allocating (GTAForge's parallel analysis, the test suite).

Fix: find the nul first (at most 2048 elements), then copy only that.

The same code is still in `unrar-ng` 0.7.7 (checked 2026-12-05).
