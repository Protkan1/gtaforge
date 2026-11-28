//! Small manual-test tool for the owner (assumption A2).
//!
//! ```text
//! cargo run -p gtaforge-rpf --example rpftool -- pack <folder> <out.rpf> [--deflate]
//! cargo run -p gtaforge-rpf --example rpftool -- list <archive.rpf>
//! ```
//!
//! `pack` turns a folder tree into an OPEN archive; sub-folders ending in
//! `.rpf` become nested archives. `list` prints every entry, including the
//! contents of nested archives. Neither touches the game folder.

use std::fs::File;
use std::io::{BufWriter, Read, Seek};
use std::path::Path;
use std::process::ExitCode;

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
        _ => {
            eprintln!(
                "usage: rpftool pack <folder> <out.rpf> [--deflate] | rpftool list <archive.rpf>"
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
