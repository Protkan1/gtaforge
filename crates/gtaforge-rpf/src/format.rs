//! On-disk structures of an RPF7 archive: header and 16-byte TOC entries.
//!
//! Every fact here cites a source from the Sources table in
//! `docs/rpf-format.md` as `[Sn]`, or an assumption from `docs/assumptions.md`
//! as `[An]`. All integers are little-endian: the magic `0x52504637` is stored
//! as the bytes `37 46 50 52` ("7FPR") [S1][S3].

/// `"RPF7"` read as a little-endian `u32` [S1][S2][S3].
pub const MAGIC: u32 = 0x5250_4637;
/// Size of the archive header in bytes [S2][S3].
pub const HEADER_SIZE: usize = 16;
/// Size of one TOC entry in bytes [S2][S3].
pub const ENTRY_SIZE: usize = 16;
/// File data offsets are counted in 512-byte blocks [S2][S3].
pub const BLOCK_SIZE: u64 = 512;

/// Encryption tag: none [S2][S3].
pub const ENC_NONE: u32 = 0;
/// Encryption tag: `"OPEN"`, unencrypted TOC [S2][S3].
pub const ENC_OPEN: u32 = 0x4E45_504F;
/// Encryption tag: AES (out of scope) [S2][S3].
pub const ENC_AES: u32 = 0x0FFF_FFF9;
/// Encryption tag: NG (out of scope) [S2][S3].
pub const ENC_NG: u32 = 0x0FEF_FFFF;

/// Second dword of every directory entry [S2][S3].
pub const DIR_IDENT: u32 = 0x7FFF_FF00;
/// `"RSC7"` as a little-endian `u32`: first dword of a resource [S3][S4][S5].
pub const RSC7_MAGIC: u32 = 0x3743_5352;
/// Size of the RSC7 header that starts every resource [S4][S5].
pub const RSC7_HEADER_SIZE: usize = 16;

/// Largest value of the 24-bit on-disk size field. For resources it is a
/// sentinel meaning "size is at least this, read it from the data" [S3].
pub const SIZE24_MAX: u32 = 0xFF_FFFF;
/// Mask for the usable 23 offset bits [S3].
pub const OFFSET_MASK: u32 = 0x7F_FFFF;
/// All-ones offset is a sentinel [S3]; usable offsets are below it.
pub const OFFSET_SENTINEL: u32 = 0x7F_FFFF;
/// Mask of the name-table length inside the header's names word [S3].
pub const NAMES_LEN_MASK: u32 = 0x0FFF_FFFF;

/// The 16-byte archive header [S2][S3].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub magic: u32,
    pub entry_count: u32,
    /// Name-table length in bytes (bits 0-27 of the names word) [S3].
    pub names_len: u32,
    /// Left shift applied to every entry's name offset (bits 28-30) [S3].
    pub name_shift: u8,
    pub encryption: u32,
}

impl Header {
    pub fn decode(b: &[u8; HEADER_SIZE]) -> Self {
        let names_word = le32(b, 8);
        Self {
            magic: le32(b, 0),
            entry_count: le32(b, 4),
            names_len: names_word & NAMES_LEN_MASK,
            // Bit 31 is "parsed but never read" [S3]; we ignore it and write 0.
            name_shift: ((names_word >> 28) & 0x7) as u8,
            encryption: le32(b, 12),
        }
    }

    pub fn encode(&self) -> [u8; HEADER_SIZE] {
        let mut b = [0u8; HEADER_SIZE];
        let names_word =
            (self.names_len & NAMES_LEN_MASK) | (u32::from(self.name_shift & 0x7) << 28);
        b[0..4].copy_from_slice(&self.magic.to_le_bytes());
        b[4..8].copy_from_slice(&self.entry_count.to_le_bytes());
        b[8..12].copy_from_slice(&names_word.to_le_bytes());
        b[12..16].copy_from_slice(&self.encryption.to_le_bytes());
        b
    }
}

/// One TOC entry as stored on disk [S2][S3].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawEntry {
    /// `u32 name_offset, u32 0x7FFFFF00, u32 first_entry, u32 entry_count`.
    Directory {
        name_offset: u32,
        first: u32,
        count: u32,
    },
    /// `u16 name_offset, u24 compressed_size (0 = stored), u24 offset_blocks,
    /// u32 uncompressed_size, u32 encrypted (0/1)`.
    Binary {
        name_offset: u16,
        compressed_size: u32,
        offset_blocks: u32,
        size: u32,
        encrypted: u32,
    },
    /// `u16 name_offset, u24 size, u24 offset_blocks | 0x800000,
    /// u32 system_flags, u32 graphics_flags`.
    Resource {
        name_offset: u16,
        size: u32,
        offset_blocks: u32,
        system_flags: u32,
        graphics_flags: u32,
    },
}

impl RawEntry {
    /// Decodes an entry. The kind is chosen by the second dword: the
    /// directory ident, else bit 31 clear = binary, set = resource [S3].
    pub fn decode(b: &[u8; ENTRY_SIZE]) -> Self {
        let second = le32(b, 4);
        if second == DIR_IDENT {
            return Self::Directory {
                name_offset: le32(b, 0),
                first: le32(b, 8),
                count: le32(b, 12),
            };
        }
        let w0 = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let name_offset = (w0 & 0xFFFF) as u16;
        let size24 = ((w0 >> 16) & 0xFF_FFFF) as u32;
        let offset_blocks = ((w0 >> 40) as u32) & OFFSET_MASK;
        if second & 0x8000_0000 == 0 {
            Self::Binary {
                name_offset,
                compressed_size: size24,
                offset_blocks,
                size: le32(b, 8),
                encrypted: le32(b, 12),
            }
        } else {
            Self::Resource {
                name_offset,
                size: size24,
                offset_blocks,
                system_flags: le32(b, 8),
                graphics_flags: le32(b, 12),
            }
        }
    }

    /// Encodes an entry. Callers keep 24-bit fields within range and offsets
    /// below [`OFFSET_SENTINEL`], so a binary entry can never look like a
    /// directory (that would need offset `0x7FFFFF`).
    pub fn encode(&self) -> [u8; ENTRY_SIZE] {
        let mut b = [0u8; ENTRY_SIZE];
        match *self {
            Self::Directory {
                name_offset,
                first,
                count,
            } => {
                b[0..4].copy_from_slice(&name_offset.to_le_bytes());
                b[4..8].copy_from_slice(&DIR_IDENT.to_le_bytes());
                b[8..12].copy_from_slice(&first.to_le_bytes());
                b[12..16].copy_from_slice(&count.to_le_bytes());
            }
            Self::Binary {
                name_offset,
                compressed_size,
                offset_blocks,
                size,
                encrypted,
            } => {
                let w0 = pack_w0(name_offset, compressed_size, offset_blocks, false);
                b[0..8].copy_from_slice(&w0.to_le_bytes());
                b[8..12].copy_from_slice(&size.to_le_bytes());
                b[12..16].copy_from_slice(&encrypted.to_le_bytes());
            }
            Self::Resource {
                name_offset,
                size,
                offset_blocks,
                system_flags,
                graphics_flags,
            } => {
                let w0 = pack_w0(name_offset, size, offset_blocks, true);
                b[0..8].copy_from_slice(&w0.to_le_bytes());
                b[8..12].copy_from_slice(&system_flags.to_le_bytes());
                b[12..16].copy_from_slice(&graphics_flags.to_le_bytes());
            }
        }
        b
    }
}

fn pack_w0(name_offset: u16, size24: u32, offset_blocks: u32, resource: bool) -> u64 {
    let mut w0 = u64::from(name_offset)
        | (u64::from(size24 & SIZE24_MAX) << 16)
        | (u64::from(offset_blocks & OFFSET_MASK) << 40);
    if resource {
        w0 |= 1 << 63;
    }
    w0
}

/// Real size of a resource whose size field is [`SIZE24_MAX`], rebuilt from
/// the first 16 bytes of its data as `b[7] | b[14]<<8 | b[5]<<16 | b[2]<<24`
/// [S3]. Unverified, see [A19].
pub fn large_resource_size(b: &[u8; 16]) -> u32 {
    u32::from(b[7]) | (u32::from(b[14]) << 8) | (u32::from(b[5]) << 16) | (u32::from(b[2]) << 24)
}

/// Writes `size` into the four header bytes [`large_resource_size`] reads
/// (A19: as in real archives whose large resources work in the game).
pub fn embed_large_size(b: &mut [u8], size: u32) {
    let [b0, b1, b2, b3] = size.to_le_bytes();
    b[7] = b0;
    b[14] = b1;
    b[5] = b2;
    b[2] = b3;
}

/// Gives a large resource read from an archive its loose RSC7 header
/// back: the magic's third byte, the version's high bytes (0: every
/// version seen is below 256) and the graphics flags' third byte (from
/// the entry). The writer only stores resources this restores exactly
/// (A19).
pub fn restore_large_header(b: &mut [u8], graphics_flags: u32) {
    if b.len() < RSC7_HEADER_SIZE {
        return;
    }
    b[2] = RSC7_MAGIC.to_le_bytes()[2];
    b[5] = 0;
    b[7] = 0;
    b[14] = graphics_flags.to_le_bytes()[2];
}

/// Whether [`restore_large_header`] gives this loose resource back byte for
/// byte once its size is embedded.
pub fn large_header_restorable(b: &[u8]) -> bool {
    b.len() >= RSC7_HEADER_SIZE && b[5] == 0 && b[7] == 0
}

pub(crate) fn le32(b: &[u8], at: usize) -> u32 {
    let mut w = [0u8; 4];
    if let Some(s) = b.get(at..at + 4) {
        w.copy_from_slice(s);
    }
    u32::from_le_bytes(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_bytes_spell_7fpr() {
        assert_eq!(&MAGIC.to_le_bytes(), b"7FPR");
        assert_eq!(&ENC_OPEN.to_le_bytes(), b"OPEN");
        assert_eq!(&RSC7_MAGIC.to_le_bytes(), b"RSC7");
    }

    #[test]
    fn header_round_trip() {
        let h = Header {
            magic: MAGIC,
            entry_count: 7,
            names_len: 0x123,
            name_shift: 3,
            encryption: ENC_OPEN,
        };
        assert_eq!(Header::decode(&h.encode()), h);
    }

    #[test]
    fn entries_round_trip() {
        let all = [
            RawEntry::Directory {
                name_offset: 5,
                first: 1,
                count: 9,
            },
            RawEntry::Binary {
                name_offset: 0xFFFF,
                compressed_size: SIZE24_MAX,
                offset_blocks: OFFSET_SENTINEL - 1,
                size: u32::MAX,
                encrypted: 0,
            },
            RawEntry::Resource {
                name_offset: 1,
                size: 0x1234,
                offset_blocks: OFFSET_SENTINEL - 1,
                system_flags: 0xDEAD_BEEF,
                graphics_flags: 0x9000_0000,
            },
        ];
        for e in all {
            assert_eq!(RawEntry::decode(&e.encode()), e);
        }
    }

    #[test]
    fn binary_with_max_usable_offset_is_not_a_directory() {
        let e = RawEntry::Binary {
            name_offset: 0,
            compressed_size: 0,
            offset_blocks: OFFSET_SENTINEL - 1,
            size: 0,
            encrypted: 0,
        };
        assert!(matches!(
            RawEntry::decode(&e.encode()),
            RawEntry::Binary { .. }
        ));
    }
}

/// Checks a resource's body the way the game loads it: after the 16-byte
/// RSC7 header comes one raw deflate stream (S4), which must inflate
/// without error and end inside the data. Returns the inflated length.
/// The page sizes the flags promise are not checked: their formula is not
/// in a public source we may use (A110).
pub fn check_resource_body(b: &[u8]) -> std::result::Result<u64, String> {
    use flate2::{Decompress, FlushDecompress, Status};
    if b.len() < 16 || &b[..4] != b"RSC7" {
        return Err("no RSC7 header".into());
    }
    let mut d = Decompress::new(false);
    let mut out = vec![0u8; 1 << 16];
    let input = &b[16..];
    loop {
        let before = d.total_in();
        let at = usize::try_from(before)
            .unwrap_or(usize::MAX)
            .min(input.len());
        let st = d
            .decompress(&input[at..], &mut out, FlushDecompress::None)
            .map_err(|e| format!("deflate stream broken: {e}"))?;
        match st {
            Status::StreamEnd => return Ok(d.total_out()),
            _ if d.total_in() == before && d.total_in() as usize >= input.len() => {
                return Err("deflate stream ends early".into());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod body_tests {
    use super::check_resource_body;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use std::io::Write;

    fn rsc(body: &[u8]) -> Vec<u8> {
        let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
        e.write_all(body).expect("deflate");
        let mut v = b"RSC7".to_vec();
        v.extend_from_slice(&[0; 12]);
        v.extend(e.finish().expect("deflate"));
        v
    }

    #[test]
    fn a_whole_stream_inflates_and_a_cut_or_broken_one_is_refused() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let ok = rsc(&body);
        assert_eq!(check_resource_body(&ok), Ok(body.len() as u64));
        assert!(check_resource_body(&ok[..ok.len() / 2]).is_err(), "cut");
        let mut bad = ok.clone();
        bad[16] = 0xff;
        assert!(check_resource_body(&bad).is_err(), "broken");
        assert!(check_resource_body(b"RSC7").is_err());
    }
}
