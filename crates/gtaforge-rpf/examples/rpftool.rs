//! Small manual-test tool for the owner (assumption A2).
//!
//! ```text
//! cargo run -p gtaforge-rpf --example rpftool -- pack <folder> <out.rpf> [--deflate]
//! cargo run -p gtaforge-rpf --example rpftool -- list <archive.rpf>
//! cargo run -p gtaforge-rpf --example rpftool -- extract <archive.rpf> <folder>
//! cargo run -p gtaforge-rpf --example rpftool -- inspect <archive.rpf>
//! ```
//!
//! `pack` turns a folder tree into an OPEN archive; sub-folders ending in
//! `.rpf` become nested archives. `list` prints every entry, including the
//! contents of nested archives. `extract` is the inverse of `pack`: nested
//! archives become folders named `*.rpf`. `inspect` dumps the raw header and
//! TOC fields (also of nested archives) plus layout facts for A15/A16/A19.
//! None of them touches the game folder.

use std::fs::File;
use std::io::{BufWriter, Read, Seek};
use std::path::Path;
use std::process::ExitCode;

use gtaforge_rpf::format::{self, BLOCK_SIZE, ENTRY_SIZE, HEADER_SIZE, Header, RawEntry};
use gtaforge_rpf::{Archive, Builder, Compression, EntryKind};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["pack", src, out, rest @ ..] => {
            let c = if rest.contains(&"--deflate") {
                Compression::Deflate
            } else {
                Compression::None
            };
            pack(Path::new(src), Path::new(out), c)
        }
        ["list", path] => File::open(path)
            .map_err(gtaforge_rpf::Error::from)
            .and_then(Archive::open)
            .and_then(|mut a| list(&mut a, "")),
        ["extract", path, dest] => File::open(path)
            .map_err(gtaforge_rpf::Error::from)
            .and_then(Archive::open)
            .and_then(|mut a| extract(&mut a, Path::new(dest))),
        ["inspect", path] => std::fs::read(path)
            .map_err(gtaforge_rpf::Error::from)
            .map(|b| inspect(&b, 0, b.len(), "")),
        _ => {
            eprintln!(
                "usage: rpftool pack <folder> <out.rpf> [--deflate] | list <rpf> | extract <rpf> <folder> | inspect <rpf>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn pack(src: &Path, out: &Path, c: Compression) -> gtaforge_rpf::Result<()> {
    let b = Builder::from_dir(src, c)?;
    let mut w = BufWriter::new(File::create(out)?);
    let len = b.write(&mut w)?;
    println!("wrote {} ({len} bytes)", out.display());
    Ok(())
}

fn list<R: Read + Seek>(a: &mut Archive<R>, indent: &str) -> gtaforge_rpf::Result<()> {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.kind))
        .collect();
    for (id, path, kind) in items {
        let what = match kind {
            EntryKind::Directory { .. } => "dir ".to_string(),
            EntryKind::Binary {
                size, compressed, ..
            } => {
                format!("bin  {size}{}", if compressed { " (deflate)" } else { "" })
            }
            EntryKind::Resource {
                size,
                system_flags,
                graphics_flags,
                ..
            } => {
                format!("rsc  {size} sys={system_flags:#010x} gfx={graphics_flags:#010x}")
            }
        };
        println!("{indent}{path}  [{what}]");
        if path.to_ascii_lowercase().ends_with(".rpf") && !kind.is_dir() {
            let mut n = a.open_nested(id)?;
            list(&mut n, &format!("{indent}    "))?;
        }
    }
    Ok(())
}

fn extract<R: Read + Seek>(a: &mut Archive<R>, dest: &Path) -> gtaforge_rpf::Result<()> {
    std::fs::create_dir_all(dest)?;
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.kind))
        .collect();
    for (id, path, kind) in items {
        let target = path.split('/').fold(dest.to_path_buf(), |p, s| p.join(s));
        if kind.is_dir() {
            std::fs::create_dir_all(&target)?;
        } else if path.to_ascii_lowercase().ends_with(".rpf") {
            let mut n = a.open_nested(id)?;
            extract(&mut n, &target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&target, a.read(id)?)?;
        }
    }
    Ok(())
}

fn raw_name_offset(r: &RawEntry) -> u32 {
    match *r {
        RawEntry::Directory { name_offset, .. } => name_offset,
        RawEntry::Binary { name_offset, .. } | RawEntry::Resource { name_offset, .. } => {
            u32::from(name_offset)
        }
    }
}

/// Raw dump of one archive that occupies `bytes[base..base + len]`.
fn inspect(bytes: &[u8], base: usize, len: usize, indent: &str) {
    let Some(arc) = bytes.get(base..base + len) else {
        println!("{indent}out of range");
        return;
    };
    let Some(h) = arc.get(..HEADER_SIZE) else {
        println!("{indent}truncated header");
        return;
    };
    let mut hb = [0u8; HEADER_SIZE];
    hb.copy_from_slice(h);
    let h = Header::decode(&hb);
    let names_word = u32::from_le_bytes([hb[8], hb[9], hb[10], hb[11]]);
    let toc_end = HEADER_SIZE + h.entry_count as usize * ENTRY_SIZE;
    let meta_end = toc_end + h.names_len as usize;
    println!(
        "{indent}header: entries={} names_len={} (word {names_word:#010x}, shift {}) enc={:#010x} archive_len={len}",
        h.entry_count, h.names_len, h.name_shift, h.encryption
    );
    println!(
        "{indent}layout: names_len%16={} meta_end={meta_end} first block after meta={}",
        h.names_len % 16,
        (meta_end as u64).div_ceil(BLOCK_SIZE)
    );
    let Some(toc) = arc.get(HEADER_SIZE..toc_end) else {
        println!("{indent}truncated TOC");
        return;
    };
    let names = arc.get(toc_end..meta_end).unwrap_or(&[]);
    let name = |off: u32| -> String {
        let at = (off as usize) << h.name_shift;
        let rest = names.get(at..).unwrap_or(&[]);
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        String::from_utf8_lossy(&rest[..end]).into_owned()
    };
    let raws: Vec<RawEntry> = toc
        .as_chunks::<ENTRY_SIZE>()
        .0
        .iter()
        .map(RawEntry::decode)
        .collect();
    let mut min_block = u32::MAX;
    for (i, r) in raws.iter().enumerate() {
        match *r {
            RawEntry::Directory {
                name_offset,
                first,
                count,
            } => {
                let kids: Vec<String> = (first..first.saturating_add(count))
                    .filter_map(|c| raws.get(c as usize))
                    .map(|k| name(raw_name_offset(k)))
                    .collect();
                let mut sorted = kids.clone();
                sorted.sort_by_key(|k| k.to_ascii_lowercase());
                println!(
                    "{indent}#{i:<3} DIR  name@{name_offset:<5} {:?} children {first}..{} sorted_lower={}",
                    name(name_offset),
                    first.saturating_add(count),
                    kids == sorted
                );
            }
            RawEntry::Binary {
                name_offset,
                compressed_size,
                offset_blocks,
                size,
                encrypted,
            } => {
                min_block = min_block.min(offset_blocks);
                let start = offset_blocks as usize * BLOCK_SIZE as usize;
                println!(
                    "{indent}#{i:<3} BIN  name@{name_offset:<5} {:?} block={offset_blocks} (byte {start}) csize={compressed_size} size={size} enc={encrypted}",
                    name(u32::from(name_offset))
                );
                let stored = if compressed_size == 0 {
                    size as usize
                } else {
                    0
                };
                if stored > 0 && arc.get(start..start + 4) == Some(b"7FPR".as_slice()) {
                    inspect(bytes, base + start, stored, &format!("{indent}    "));
                }
            }
            RawEntry::Resource {
                name_offset,
                size,
                offset_blocks,
                system_flags,
                graphics_flags,
            } => {
                min_block = min_block.min(offset_blocks);
                let start = offset_blocks as usize * BLOCK_SIZE as usize;
                let first16 = arc.get(start..start + 16).unwrap_or(&[]);
                let head: Vec<String> = first16.iter().map(|b| format!("{b:02x}")).collect();
                let mut big = String::new();
                if size == format::SIZE24_MAX && first16.len() == 16 {
                    let mut b16 = [0u8; 16];
                    b16.copy_from_slice(first16);
                    big = format!(
                        " LARGE: S3 formula gives {}",
                        format::large_resource_size(&b16)
                    );
                }
                println!(
                    "{indent}#{i:<3} RSC  name@{name_offset:<5} {:?} block={offset_blocks} size={size}{big} sys={system_flags:#010x} gfx={graphics_flags:#010x} head={}",
                    name(u32::from(name_offset)),
                    head.join(" ")
                );
            }
        }
    }
    if min_block != u32::MAX {
        println!("{indent}layout: lowest data block={min_block}");
    }
}
