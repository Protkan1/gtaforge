//! Corrupt, truncated and hostile input must give errors, never panics.

use gtaforge_rpf::format::{ENC_AES, ENC_NG, ENC_OPEN, Header, MAGIC, RawEntry};
use gtaforge_rpf::{Archive, Builder, Compression, Error, Limits};

fn fixture() -> Vec<u8> {
    let mut inner = Builder::new().with_compression(Compression::Deflate);
    inner
        .add_file("inner/a.meta", b"<a/>".repeat(100))
        .expect("add");
    let mut b = Builder::new().with_compression(Compression::Deflate);
    b.add_file("content.xml", b"<content/>".repeat(50))
        .expect("add");
    b.add_file("data/raw.bin", (0..700u32).map(|i| (i * 7) as u8).collect())
        .expect("add");
    let mut res = b"RSC7".to_vec();
    res.extend_from_slice(&[2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
    res.extend_from_slice(&[9; 100]);
    b.add_file("stream/x.ytd", res).expect("add");
    b.add_nested("x64/vehicles.rpf", inner).expect("nest");
    b.to_bytes().expect("build")
}

/// Opens and reads everything, including nested archives. Any error is fine;
/// a panic fails the test.
fn exercise(bytes: Vec<u8>) {
    let limits = Limits {
        max_entry_size: 1 << 20,
        ..Limits::default()
    };
    let Ok(mut a) = Archive::open_with_limits(std::io::Cursor::new(bytes), limits) else {
        return;
    };
    let ids: Vec<_> = a.list().into_iter().map(|(id, _)| id).collect();
    for id in ids {
        let _ = a.read(id);
        if let Ok(mut n) = a.open_nested(id) {
            let nids: Vec<_> = n.list().into_iter().map(|(id, _)| id).collect();
            for nid in nids {
                let _ = n.read(nid);
            }
        }
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn every_truncation_is_handled() {
    let full = fixture();
    for len in 0..full.len() {
        exercise(full[..len].to_vec());
    }
}

#[test]
fn random_mutations_never_panic() {
    let base = fixture();
    // Mutations focus on the metadata area, where they matter most.
    let meta = 16 + 16 * 16 + 256;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..4000 {
        let mut b = base.clone();
        for _ in 0..1 + rng.below(8) {
            let at = if rng.below(4) == 0 {
                rng.below(b.len())
            } else {
                rng.below(meta.min(b.len()))
            };
            match rng.below(3) {
                0 => b[at] ^= 1 << rng.below(8),
                1 => b[at] = rng.next() as u8,
                _ => b[at] = [0x00, 0xFF, 0x7F, 0x80][rng.below(4)],
            }
        }
        exercise(b);
    }
}

#[test]
fn random_garbage_never_panics() {
    let mut rng = Rng(42);
    for _ in 0..500 {
        let len = rng.below(4096);
        let mut b: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if b.len() >= 16 {
            b[..4].copy_from_slice(b"7FPR");
            b[12..16].copy_from_slice(&ENC_OPEN.to_le_bytes());
        }
        exercise(b);
    }
}

fn header(entry_count: u32, names_len: u32, encryption: u32) -> Vec<u8> {
    Header {
        magic: MAGIC,
        entry_count,
        names_len,
        name_shift: 0,
        encryption,
    }
    .encode()
    .to_vec()
}

#[test]
fn bad_magic_and_encryption_are_reported() {
    assert!(matches!(
        Archive::from_bytes(b"RPF7xxxxxxxxxxxx".to_vec()),
        Err(Error::NotRpf7 { .. })
    ));
    for tag in [ENC_AES, ENC_NG] {
        assert!(matches!(
            Archive::from_bytes(header(1, 0, tag)),
            Err(Error::Encrypted { .. })
        ));
    }
    assert!(matches!(
        Archive::from_bytes(header(1, 0, 0x1234)),
        Err(Error::UnknownEncryption { tag: 0x1234 })
    ));
    assert!(matches!(
        Archive::from_bytes(vec![]),
        Err(Error::Truncated(_))
    ));
}

#[test]
fn huge_counts_are_refused_before_allocating() {
    assert!(matches!(
        Archive::from_bytes(header(u32::MAX, 0, ENC_OPEN)),
        Err(Error::LimitExceeded(_))
    ));
    assert!(matches!(
        Archive::from_bytes(header(1, 0x0FFF_FFFF, ENC_OPEN)),
        Err(Error::LimitExceeded(_))
    ));
    assert!(matches!(
        Archive::from_bytes(header(1000, 0, ENC_OPEN)),
        Err(Error::Truncated(_))
    ));
}

/// Root + given entries, a name table with names "a","b","c" and some data.
fn hand(entries: &[RawEntry]) -> Vec<u8> {
    let names = b"\0a\0b\0c\0\0\0\0\0\0\0\0\0";
    let mut v = header(entries.len() as u32, names.len() as u32, ENC_OPEN);
    for e in entries {
        v.extend_from_slice(&e.encode());
    }
    v.extend_from_slice(names);
    v.resize(1024, 0);
    v
}

fn dir(first: u32, count: u32) -> RawEntry {
    RawEntry::Directory {
        name_offset: 0,
        first,
        count,
    }
}

fn bin(name_offset: u16, offset_blocks: u32, size: u32, compressed_size: u32) -> RawEntry {
    RawEntry::Binary {
        name_offset,
        compressed_size,
        offset_blocks,
        size,
        encrypted: 0,
    }
}

#[test]
fn structural_corruption_is_detected() {
    let cases: Vec<(&str, Vec<RawEntry>)> = vec![
        ("root is a file", vec![bin(1, 1, 1, 0)]),
        ("children past the end", vec![dir(1, 5), bin(1, 1, 1, 0)]),
        (
            "directory cycle",
            vec![
                dir(1, 1),
                RawEntry::Directory {
                    name_offset: 1,
                    first: 1,
                    count: 1,
                },
            ],
        ),
        ("root as its own child", vec![dir(0, 1)]),
        ("data past the end", vec![dir(1, 1), bin(1, 1, 10_000, 0)]),
        ("data overlaps the TOC", vec![dir(1, 1), bin(1, 0, 4, 0)]),
        (
            "name offset out of range",
            vec![dir(1, 1), bin(500, 1, 1, 0)],
        ),
        ("empty name", vec![dir(1, 1), bin(0, 1, 1, 0)]),
        (
            "duplicate names",
            vec![dir(1, 2), bin(1, 1, 1, 0), bin(1, 1, 1, 0)],
        ),
        (
            "bad encryption flag",
            vec![
                dir(1, 1),
                RawEntry::Binary {
                    name_offset: 1,
                    compressed_size: 0,
                    offset_blocks: 1,
                    size: 1,
                    encrypted: 7,
                },
            ],
        ),
    ];
    for (what, entries) in cases {
        match Archive::from_bytes(hand(&entries)) {
            Err(Error::Corrupt(_)) => {}
            other => panic!("{what}: expected Corrupt, got {other:?}"),
        }
    }
}

#[test]
fn bad_deflate_data_is_an_error_on_read() {
    // Compressed entry whose bytes are not valid DEFLATE.
    let mut v = hand(&[dir(1, 1), bin(1, 1, 100, 16)]);
    v[512..528].copy_from_slice(&[0xFF; 16]);
    let mut a = Archive::from_bytes(v).expect("open");
    assert!(matches!(a.read_path("a"), Err(Error::Corrupt(_))));
}

#[test]
fn deflate_bomb_is_bounded_by_declared_size() {
    // 1 MiB of zeros deflates to ~1 KiB; declare only 10 bytes.
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    std::io::Write::write_all(&mut enc, &vec![0u8; 1 << 20]).expect("deflate");
    let packed = enc.finish().expect("finish");
    let mut v = hand(&[dir(1, 1), bin(1, 1, 10, packed.len() as u32)]);
    v.truncate(512);
    v.extend_from_slice(&packed);
    let mut a = Archive::from_bytes(v).expect("open");
    assert!(matches!(a.read_path("a"), Err(Error::Corrupt(_))));
}

#[test]
fn entry_size_limit_is_enforced() {
    let v = hand(&[dir(1, 1), bin(1, 1, 400, 0)]);
    let limits = Limits {
        max_entry_size: 100,
        ..Limits::default()
    };
    let mut a = Archive::open_with_limits(std::io::Cursor::new(v), limits).expect("open");
    assert!(matches!(a.read_path("a"), Err(Error::LimitExceeded(_))));
}

#[test]
fn directory_depth_is_bounded() {
    let mut b = Builder::new();
    let deep = (0..70)
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join("/");
    b.add_file(&format!("{deep}/f"), vec![1]).expect("add");
    let bytes = b.to_bytes().expect("build");
    assert!(matches!(
        Archive::from_bytes(bytes),
        Err(Error::LimitExceeded(_))
    ));
}

#[test]
fn nesting_depth_is_bounded() {
    let mut b = Builder::new();
    b.add_file("leaf.txt", vec![1]).expect("add");
    for _ in 0..4 {
        let mut outer = Builder::new();
        outer.add_nested("n.rpf", b).expect("nest");
        b = outer;
    }
    let limits = Limits {
        max_nesting: 2,
        ..Limits::default()
    };
    let mut a0 =
        Archive::open_with_limits(std::io::Cursor::new(b.to_bytes().expect("build")), limits)
            .expect("open");
    let mut a1 = a0.open_nested_path("n.rpf").expect("1");
    let mut a2 = a1.open_nested_path("n.rpf").expect("2");
    assert!(matches!(
        a2.open_nested_path("n.rpf"),
        Err(Error::LimitExceeded(_))
    ));
}

#[test]
fn extract_refuses_windows_hostile_names() {
    let mut b = Builder::new();
    b.add_file("ok.txt", vec![1]).expect("add");
    b.add_file("con", vec![1]).expect("add");
    let mut a = Archive::from_bytes(b.to_bytes().expect("build")).expect("open");
    let dest = tempfile::tempdir().expect("tmp");
    assert!(matches!(
        a.extract_all(&dest.path().join("out")),
        Err(Error::InvalidName(_))
    ));
    assert!(
        !dest.path().join("out").exists(),
        "nothing is written before validation"
    );
}
