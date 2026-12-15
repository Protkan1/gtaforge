//! Round trip: build → write → read → compare. All fixtures are built in code.

use std::collections::BTreeMap;
use std::io::{Cursor, Seek, SeekFrom, Write};

use gtaforge_rpf::format::{self, BLOCK_SIZE, ENC_OPEN, Header, MAGIC, RawEntry};
use gtaforge_rpf::{Archive, Builder, Compression, EntryKind, Error};

/// Deterministic pseudo-random bytes (xorshift), so tests need no extra crates.
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

/// A fake resource: an RSC7 header followed by arbitrary payload bytes.
fn fake_resource(version: u32, sys: u32, gfx: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(b"RSC7");
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&sys.to_le_bytes());
    v.extend_from_slice(&gfx.to_le_bytes());
    v.extend_from_slice(payload);
    v
}

/// Reads every file of an archive into `path -> bytes`.
fn read_all<R: std::io::Read + Seek>(a: &mut Archive<R>) -> BTreeMap<String, Vec<u8>> {
    let files: Vec<_> = a
        .list()
        .into_iter()
        .filter(|(_, e)| !e.kind.is_dir())
        .map(|(id, e)| (id, e.path.clone()))
        .collect();
    files
        .into_iter()
        .map(|(id, p)| (p, a.read(id).expect("read")))
        .collect()
}

fn sample_files() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (
            "content.xml",
            b"<?xml version=\"1.0\"?><CDataFileMgr__ContentsOfDataFileXml/>".to_vec(),
        ),
        ("setup2.xml", b"<SSetupData/>".to_vec()),
        ("common/data/handling.meta", noise(1, 3000)),
        (
            "common/data/vehicles.meta",
            b"<CVehicleModelInfo__InitDataList/>".repeat(200),
        ),
        ("common/data/empty.meta", Vec::new()),
        ("x64/audio/sfx/exactly_one_block.awc", noise(2, 512)),
        ("x64/audio/sfx/one_more.awc", noise(3, 513)),
    ]
}

fn sample(compression: Compression) -> Builder {
    let mut b = Builder::new().with_compression(compression);
    for (p, d) in sample_files() {
        b.add_file(p, d).expect("add");
    }
    b.add_dir("x64/data/empty_dir").expect("dir");
    b
}

#[test]
fn round_trip_plain_and_compressed() {
    for c in [Compression::None, Compression::Deflate] {
        let bytes = sample(c).to_bytes().expect("build");
        let mut a = Archive::from_bytes(bytes).expect("open");
        let got = read_all(&mut a);
        let want: BTreeMap<String, Vec<u8>> = sample_files()
            .into_iter()
            .map(|(p, d)| (p.to_string(), d))
            .collect();
        assert_eq!(got, want, "{c:?}");
        let empty = a.find("x64/data/empty_dir").expect("empty dir");
        assert!(a.entry(empty).expect("entry").kind.is_dir());
        assert!(a.children(empty).is_empty());
    }
}

#[test]
fn deflate_actually_compresses_repetitive_data() {
    let bytes = sample(Compression::Deflate).to_bytes().expect("build");
    let a = Archive::from_bytes(bytes).expect("open");
    let id = a.find("common/data/vehicles.meta").expect("find");
    match a.entry(id).expect("entry").kind {
        EntryKind::Binary {
            compressed,
            stored_size,
            size,
            ..
        } => {
            assert!(compressed);
            assert!(stored_size < size);
        }
        k => panic!("unexpected {k:?}"),
    }
    // Incompressible noise falls back to stored.
    let id = a.find("common/data/handling.meta").expect("find");
    assert!(matches!(
        a.entry(id).expect("entry").kind,
        EntryKind::Binary {
            compressed: false,
            ..
        }
    ));
}

#[test]
fn header_and_layout_match_the_documented_format() {
    let bytes = sample(Compression::None).to_bytes().expect("build");
    let mut hb = [0u8; 16];
    hb.copy_from_slice(&bytes[..16]);
    let h = Header::decode(&hb);
    assert_eq!(&bytes[..4], b"7FPR");
    assert_eq!(h.magic, MAGIC);
    assert_eq!(h.encryption, ENC_OPEN);
    assert_eq!(h.names_len % 16, 0);
    assert_eq!(bytes.len() as u64 % BLOCK_SIZE, 0);
    let mut eb = [0u8; 16];
    eb.copy_from_slice(&bytes[16..32]);
    match RawEntry::decode(&eb) {
        RawEntry::Directory {
            name_offset: 0,
            first: 1,
            ..
        } => {}
        e => panic!("root entry is {e:?}"),
    }
}

#[test]
fn output_is_deterministic() {
    let a = sample(Compression::Deflate).to_bytes().expect("build");
    let b = sample(Compression::Deflate).to_bytes().expect("build");
    assert_eq!(a, b);
}

#[test]
fn children_are_sorted_case_insensitively_and_lookup_ignores_case() {
    let mut b = Builder::new();
    for n in ["Zeta.txt", "alpha.txt", "Beta.txt", "_under.txt"] {
        b.add_file(n, n.as_bytes().to_vec()).expect("add");
    }
    let a = Archive::from_bytes(b.to_bytes().expect("build")).expect("open");
    let names: Vec<_> = a
        .children(a.root())
        .into_iter()
        .map(|id| a.entry(id).expect("entry").name.clone())
        .collect();
    assert_eq!(names, ["_under.txt", "alpha.txt", "Beta.txt", "Zeta.txt"]);
    assert!(a.find("ZETA.TXT").is_some());
    assert!(a.find("\\beta.txt").is_some());
}

#[test]
fn nested_archives_round_trip_three_levels_deep() {
    let mut inner = Builder::new().with_compression(Compression::Deflate);
    inner
        .add_file("deep/inner.txt", b"innermost".to_vec())
        .expect("add");
    let mut middle = Builder::new();
    middle
        .add_file(
            "vehicles/car.yft",
            fake_resource(162, 0x10, 0x20, &noise(4, 900)),
        )
        .expect("add");
    middle.add_nested("more/inner.rpf", inner).expect("nest");
    let mut outer = Builder::new();
    outer
        .add_file("content.xml", b"<x/>".to_vec())
        .expect("add");
    outer
        .add_nested("x64/levels/gta5/vehicles.rpf", middle)
        .expect("nest");

    let mut a = Archive::from_bytes(outer.to_bytes().expect("build")).expect("open");
    assert_eq!(a.read_path("content.xml").expect("read"), b"<x/>");
    let mut m = a
        .open_nested_path("x64/levels/gta5/vehicles.rpf")
        .expect("middle");
    let yft = m.read_path("vehicles/car.yft").expect("yft");
    assert_eq!(yft, fake_resource(162, 0x10, 0x20, &noise(4, 900)));
    let mut i = m.open_nested_path("more/inner.rpf").expect("inner");
    assert_eq!(i.read_path("deep/inner.txt").expect("read"), b"innermost");
}

#[test]
fn compressed_nested_archive_is_inflated_into_memory() {
    // Our writer never deflates nested archives, but other writers might.
    // Store an archive under a non-.rpf name so Deflate applies, then open
    // that entry as a nested archive.
    let mut inner = Builder::new();
    inner.add_file("a.txt", b"aaaa".repeat(500)).expect("add");
    let inner_bytes = inner.to_bytes().expect("inner");
    let mut outer = Builder::new().with_compression(Compression::Deflate);
    outer.add_file("packed.bin", inner_bytes).expect("add");
    let mut a = Archive::from_bytes(outer.to_bytes().expect("build")).expect("open");
    let id = a.find("packed.bin").expect("find");
    assert!(matches!(
        a.entry(id).expect("e").kind,
        EntryKind::Binary {
            compressed: true,
            ..
        }
    ));
    let mut n = a.open_nested(id).expect("nested");
    assert_eq!(n.read_path("a.txt").expect("read"), b"aaaa".repeat(500));
}

#[test]
fn resources_keep_flags_and_bytes() {
    let res = fake_resource(13, 0x1234_5678, 0x9000_0000, &noise(5, 5000));
    let mut b = Builder::new().with_compression(Compression::Deflate);
    b.add_file("stream/car.ytd", res.clone()).expect("add");
    // Too short for an RSC7 header: stays binary.
    b.add_file("stream/short.ytd", b"RSC7".to_vec())
        .expect("add");
    let mut a = Archive::from_bytes(b.to_bytes().expect("build")).expect("open");
    let id = a.find("stream/car.ytd").expect("find");
    match a.entry(id).expect("entry").kind {
        EntryKind::Resource {
            system_flags,
            graphics_flags,
            size,
            ..
        } => {
            assert_eq!(system_flags, 0x1234_5678);
            assert_eq!(graphics_flags, 0x9000_0000);
            assert_eq!(size as usize, res.len());
        }
        k => panic!("unexpected {k:?}"),
    }
    assert_eq!(a.read(id).expect("read"), res);
    let id = a.find("stream/short.ytd").expect("find");
    assert!(matches!(
        a.entry(id).expect("e").kind,
        EntryKind::Binary { .. }
    ));
}

#[test]
fn many_entries_and_long_names_use_name_shift() {
    // 3000 names of ~60 bytes overflow 16-bit name offsets, so the writer
    // must switch to a shifted name table.
    let mut b = Builder::new();
    let mut want = BTreeMap::new();
    for i in 0..3000u32 {
        let path = format!(
            "dir{:02}/file_with_a_rather_long_name_number_{i:06}.meta",
            i % 37
        );
        let data = i.to_le_bytes().to_vec();
        b.add_file(&path, data.clone()).expect("add");
        want.insert(path, data);
    }
    let long = "n".repeat(gtaforge_rpf::MAX_NAME_LEN);
    b.add_file(&long, b"long".to_vec()).expect("add");
    want.insert(long, b"long".to_vec());
    let bytes = b.to_bytes().expect("build");
    let mut hb = [0u8; 16];
    hb.copy_from_slice(&bytes[..16]);
    assert!(
        Header::decode(&hb).name_shift > 0,
        "expected a shifted name table"
    );
    let mut a = Archive::from_bytes(bytes).expect("open");
    assert_eq!(read_all(&mut a), want);
}

#[test]
fn empty_archive_round_trips() {
    let a = Archive::from_bytes(Builder::new().to_bytes().expect("build")).expect("open");
    assert!(a.is_empty());
    assert!(a.list().is_empty());
}

#[test]
fn builder_rejects_bad_paths_and_conflicts() {
    let mut b = Builder::new();
    for p in ["", "a/../b", "./x", "a/\0"] {
        assert!(b.add_file(p, vec![]).is_err(), "{p:?}");
    }
    b.add_file("a/b.txt", vec![]).expect("add");
    assert!(
        b.add_file("A/B.TXT", vec![]).is_err(),
        "case-insensitive duplicate"
    );
    assert!(b.add_file("a/b.txt/c", vec![]).is_err(), "file used as dir");
    assert!(
        b.add_file(&"x".repeat(gtaforge_rpf::MAX_NAME_LEN + 1), vec![])
            .is_err()
    );
}

#[test]
fn large_resources_round_trip_byte_for_byte_a19() {
    // Header bytes like Mai.ytd's (graphics flags 0xDE040C00: byte 14 set)
    // and a .yft; sizes on both sides of the sentinel, also inside a nested
    // archive as in a built pack.
    let ytd = fake_resource(13, 0x0002_0000, 0xDE04_0C00, &noise(1, 21_448_527 - 16));
    let yft = fake_resource(162, 0xA000_1000, 0x2000_0000, &noise(2, 16_777_215 - 16));
    let small = fake_resource(165, 0xA000_0F63, 0x5000_0000, &noise(3, 1000));
    let mut inner = Builder::new();
    inner.add_file("Mai.ytd", ytd.clone()).expect("add");
    inner.add_file("Mai.yft", yft.clone()).expect("add");
    let mut b = Builder::new();
    b.add_file("small.ydd", small.clone()).expect("add");
    b.add_file("x/big.ytd", ytd.clone()).expect("add");
    b.add_nested("peds.rpf", inner).expect("nest");
    let bytes = b.to_bytes().expect("build");
    let mut a = Archive::from_bytes(bytes.clone()).expect("open");
    let id = a.find("x/big.ytd").expect("entry");
    match a.entry(id).expect("e").kind {
        gtaforge_rpf::EntryKind::Resource {
            size,
            graphics_flags,
            ..
        } => {
            assert_eq!(size as usize, ytd.len(), "real size from the header");
            assert_eq!(graphics_flags, 0xDE04_0C00);
        }
        ref k => panic!("{k:?}"),
    }
    assert_eq!(a.read_path("x/big.ytd").expect("read"), ytd);
    assert_eq!(a.read_path("small.ydd").expect("read"), small);
    let mut n = a.open_nested_path("peds.rpf").expect("nested");
    assert_eq!(n.read_path("Mai.ytd").expect("read"), ytd);
    assert_eq!(n.read_path("Mai.yft").expect("read"), yft);
    // Stored as real archives store it: sentinel, size in header bytes.
    let pos = bytes
        .windows(4)
        .position(|w| w == [0x52, 0x53, 0x01, 0x37])
        .expect("large header with its size byte");
    let mut h = [0u8; 16];
    h.copy_from_slice(&bytes[pos..pos + 16]);
    assert_eq!(format::large_resource_size(&h) as usize, ytd.len());
}

#[test]
fn a_large_resource_whose_header_cannot_come_back_is_refused() {
    let mut b = Builder::new();
    let big = fake_resource(0x100, 0, 0, &vec![0u8; format::SIZE24_MAX as usize]);
    b.add_file("big.ytd", big).expect("add");
    assert!(matches!(b.to_bytes(), Err(Error::Build(_))));
}

#[test]
fn writes_at_a_non_zero_stream_position() {
    let mut c = Cursor::new(Vec::new());
    c.write_all(b"prefix--").expect("prefix");
    let len = sample(Compression::Deflate).write(&mut c).expect("write");
    assert_eq!(c.position(), 8 + len);
    let bytes = c.into_inner()[8..].to_vec();
    let mut a = Archive::from_bytes(bytes).expect("open");
    assert_eq!(a.read_path("setup2.xml").expect("read"), b"<SSetupData/>");
}

#[test]
fn from_dir_and_extract_all_round_trip_on_disk() {
    let src = tempfile::tempdir().expect("tmp");
    let root = src.path();
    let write = |rel: &str, data: &[u8]| {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, data).expect("write");
    };
    write("content.xml", b"<content/>");
    write(
        "x64/levels/gta5/vehicles.rpf/mycar.yft",
        &fake_resource(162, 1, 2, b"model"),
    );
    write(
        "x64/levels/gta5/vehicles.rpf/mycar.ytd",
        &fake_resource(13, 3, 4, b"texture"),
    );
    write(
        "common/data/carvariations.meta",
        b"<CVehicleModelInfoVariation/>",
    );
    std::fs::create_dir_all(root.join("x64/empty")).expect("mkdir");

    let b = Builder::from_dir(root, Compression::Deflate).expect("from_dir");
    let out = tempfile::tempdir().expect("tmp");
    let rpf = out.path().join("dlc.rpf");
    let mut f = std::fs::File::create(&rpf).expect("create");
    b.write(&mut f).expect("write");
    drop(f);

    let mut a = Archive::open(std::fs::File::open(&rpf).expect("open")).expect("parse");
    let id = a.find("x64/levels/gta5/vehicles.rpf").expect("nested");
    assert!(matches!(
        a.entry(id).expect("e").kind,
        EntryKind::Binary {
            compressed: false,
            ..
        }
    ));
    {
        let mut n = a.open_nested(id).expect("nested");
        assert_eq!(
            n.read_path("mycar.ytd").expect("ytd"),
            fake_resource(13, 3, 4, b"texture")
        );
    }

    let dest = out.path().join("extracted");
    a.extract_all(&dest).expect("extract");
    assert_eq!(
        std::fs::read(dest.join("content.xml")).expect("read"),
        b"<content/>"
    );
    assert!(dest.join("x64/empty").is_dir());
    let nested = std::fs::read(dest.join("x64/levels/gta5/vehicles.rpf")).expect("nested file");
    let mut n = Archive::from_bytes(nested).expect("nested parse");
    assert_eq!(
        n.read_path("mycar.yft").expect("yft"),
        fake_resource(162, 1, 2, b"model")
    );
}

#[test]
fn reads_a_hand_assembled_archive() {
    // Built byte by byte from the documented structures, independent of our
    // writer: root dir + one stored binary file "a.txt" at block 1.
    let mut v = Vec::new();
    v.extend_from_slice(
        &Header {
            magic: MAGIC,
            entry_count: 2,
            names_len: 16,
            name_shift: 0,
            encryption: ENC_OPEN,
        }
        .encode(),
    );
    v.extend_from_slice(
        &RawEntry::Directory {
            name_offset: 0,
            first: 1,
            count: 1,
        }
        .encode(),
    );
    v.extend_from_slice(
        &RawEntry::Binary {
            name_offset: 1,
            compressed_size: 0,
            offset_blocks: 1,
            size: 5,
            encrypted: 0,
        }
        .encode(),
    );
    v.extend_from_slice(b"\0a.txt\0\0\0\0\0\0\0\0\0\0");
    v.resize(512, 0);
    v.extend_from_slice(b"hello");
    let mut c = Cursor::new(v);
    c.seek(SeekFrom::Start(0)).expect("seek");
    let mut a = Archive::open(c).expect("open");
    assert_eq!(a.read_path("a.txt").expect("read"), b"hello");
}
