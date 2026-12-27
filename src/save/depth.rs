//! E102 preparatory byte-level framing shared by disk and E103 tile transfer.
//! No Bevy, world allocation or Postcard schema dependency. The future caller
//! validates geometry/profile, material and completion in a detached staging
//! world. FNV-1a detects corruption only; not authentication or encryption.
use std::io::{Read, Seek, SeekFrom};

pub const SAVE_MAGIC: &[u8; 8] = b"EISPLAN1";
/// Same validated V4 payload, but a separate, deliberately incompatible origin.
pub const TEST_SAVE_MAGIC: &[u8; 8] = b"EISTEST1";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveKind {
    Official,
    Isolated,
}
impl SaveKind {
    pub fn magic(self) -> &'static [u8; 8] {
        match self {
            Self::Official => SAVE_MAGIC,
            Self::Isolated => TEST_SAVE_MAGIC,
        }
    }
}
pub const SAVE_HEADER_BYTES: usize = 28;
pub const MAX_SAVE_PAYLOAD: usize = 256 << 20;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn update_checksum(state: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(state, |h, &b| (h ^ u64::from(b)).wrapping_mul(FNV_PRIME))
}

pub fn checksum(bytes: &[u8]) -> u64 {
    update_checksum(FNV_OFFSET, bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub version: u32,
    pub payload_len: usize,
    pub digest: u64,
}

impl Envelope {
    /// Reject magic, version, impossible length, mismatched file length and
    /// over-limit declarations before reserving any payload memory.
    pub fn parse(
        header: &[u8; SAVE_HEADER_BYTES],
        file_len: u64,
        versions: &[u32],
    ) -> Result<Self, String> {
        Self::parse_kind(header, file_len, versions, SaveKind::Official)
    }
    pub fn parse_kind(
        header: &[u8; SAVE_HEADER_BYTES],
        file_len: u64,
        versions: &[u32],
        kind: SaveKind,
    ) -> Result<Self, String> {
        if &header[..8] == TEST_SAVE_MAGIC && kind == SaveKind::Official {
            return Err("Testspielstand kann nicht regulär geladen werden.".into());
        }
        if &header[..8] != kind.magic() {
            return Err("Keine gültige Eisplanet-Spielstanddatei.".into());
        }
        let version = u32::from_le_bytes(header[8..12].try_into().unwrap());
        if !versions.contains(&version) {
            return Err(format!("Inkompatible Spielstandversion {version}."));
        }
        let len = u64::from_le_bytes(header[12..20].try_into().unwrap());
        if len > MAX_SAVE_PAYLOAD as u64 {
            return Err("Spielstand überschreitet 256 MiB.".into());
        }
        if len.checked_add(SAVE_HEADER_BYTES as u64) != Some(file_len) {
            return Err("Spielstand hat eine falsche Länge.".into());
        }
        Ok(Self {
            version,
            payload_len: len as usize,
            digest: u64::from_le_bytes(header[20..28].try_into().unwrap()),
        })
    }

    pub fn for_payload(version: u32, payload: &[u8]) -> Result<Self, String> {
        if payload.len() > MAX_SAVE_PAYLOAD {
            return Err("Spielstand überschreitet 256 MiB.".into());
        }
        Ok(Self {
            version,
            payload_len: payload.len(),
            digest: checksum(payload),
        })
    }

    pub fn header(self) -> [u8; SAVE_HEADER_BYTES] {
        self.header_kind(SaveKind::Official)
    }
    pub fn header_kind(self, kind: SaveKind) -> [u8; SAVE_HEADER_BYTES] {
        let mut header = [0; SAVE_HEADER_BYTES];
        header[..8].copy_from_slice(kind.magic());
        header[8..12].copy_from_slice(&self.version.to_le_bytes());
        header[12..20].copy_from_slice(&(self.payload_len as u64).to_le_bytes());
        header[20..28].copy_from_slice(&self.digest.to_le_bytes());
        header
    }
}

/// Menu-only envelope preview: inspect exactly the fixed header and the
/// supplied file length, never the payload, digest, schema or generated world.
/// A successful preview is explicitly NOT a validated save or load permit.
/// The real read_envelope path still checks the complete body and its digest.
pub fn preview_envelope(
    reader: &mut impl Read,
    file_len: u64,
    versions: &[u32],
) -> Result<Envelope, String> {
    preview_envelope_for(reader, file_len, versions, SaveKind::Official)
}
pub fn preview_envelope_for(
    reader: &mut impl Read,
    file_len: u64,
    versions: &[u32],
    kind: SaveKind,
) -> Result<Envelope, String> {
    let mut header = [0; SAVE_HEADER_BYTES];
    reader
        .read_exact(&mut header)
        .map_err(|e| format!("Spielstandkopf konnte nicht gelesen werden: {e}"))?;
    let spec = Envelope::parse_kind(&header, file_len, versions, kind)?;
    if spec.payload_len == 0 {
        return Err("Spielstand enthält keine Rundendaten.".into());
    }
    Ok(spec)
}

/// Stream a fixed buffer over the file before allocating a large body. The
/// metadata length is checked exactly, then the stream itself is checked to
/// EOF so a race/truncated read is not accepted. V1/V2/V3 use the same header.
pub fn verify_envelope(
    reader: &mut (impl Read + Seek),
    file_len: u64,
    versions: &[u32],
) -> Result<Envelope, String> {
    verify_envelope_for(reader, file_len, versions, SaveKind::Official)
}
pub fn verify_envelope_for(
    reader: &mut (impl Read + Seek),
    file_len: u64,
    versions: &[u32],
    kind: SaveKind,
) -> Result<Envelope, String> {
    let io_err = |e: std::io::Error| format!("Spielstand konnte nicht gelesen werden: {e}");
    reader.seek(SeekFrom::Start(0)).map_err(io_err)?;
    let mut header = [0; SAVE_HEADER_BYTES];
    reader.read_exact(&mut header).map_err(io_err)?;
    let spec = Envelope::parse_kind(&header, file_len, versions, kind)?;
    let mut chunk = [0; 64 << 10];
    let mut remain = spec.payload_len;
    let mut digest = FNV_OFFSET;
    while remain != 0 {
        let take = remain.min(chunk.len());
        reader.read_exact(&mut chunk[..take]).map_err(io_err)?;
        digest = update_checksum(digest, &chunk[..take]);
        remain -= take;
    }
    let mut extra = [0];
    if digest != spec.digest || reader.read(&mut extra).map_err(io_err)? != 0 {
        return Err("Spielstand beschädigt (Prüfsumme oder Länge falsch).".into());
    }
    Ok(spec)
}

/// For the current Postcard payload decoder. A valid large file is read twice,
/// deliberately: corruption/oversize is rejected before large allocation;
/// the second hash and EOF check catch changes between the two passes.
pub fn read_envelope(
    reader: &mut (impl Read + Seek),
    file_len: u64,
    versions: &[u32],
) -> Result<(Envelope, Vec<u8>), String> {
    read_envelope_for(reader, file_len, versions, SaveKind::Official)
}
pub fn read_envelope_for(
    reader: &mut (impl Read + Seek),
    file_len: u64,
    versions: &[u32],
    kind: SaveKind,
) -> Result<(Envelope, Vec<u8>), String> {
    let spec = verify_envelope_for(reader, file_len, versions, kind)?;
    let io_err = |e: std::io::Error| format!("Spielstand konnte nicht gelesen werden: {e}");
    reader.seek(SeekFrom::Start(0)).map_err(io_err)?;
    let mut header = [0; SAVE_HEADER_BYTES];
    reader.read_exact(&mut header).map_err(io_err)?;
    if header != spec.header_kind(kind) {
        return Err("Spielstand wurde während des Lesens verändert.".into());
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(spec.payload_len)
        .map_err(|_| "Spielstand ist zu groß für den verfügbaren Speicher.")?;
    bytes.resize(spec.payload_len, 0);
    reader.read_exact(&mut bytes).map_err(io_err)?;
    let mut extra = [0];
    if checksum(&bytes) != spec.digest || reader.read(&mut extra).map_err(io_err)? != 0 {
        return Err("Spielstand wurde während des Lesens verändert.".into());
    }
    Ok((spec, bytes))
}

/// A Postcard std::io sink whose reservation is bounded before any extension.
/// Useful for metadata as well as future small network messages. No huge
/// temporary serialization buffer followed by a too-late size check.
pub struct BoundedVec {
    bytes: Vec<u8>,
    limit: usize,
}
impl BoundedVec {
    pub fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit: limit.min(MAX_SAVE_PAYLOAD),
        }
    }
    pub fn into_inner(self) -> Vec<u8> {
        self.bytes
    }
}
impl std::io::Write for BoundedVec {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        use std::io::{Error, ErrorKind};
        let next = self
            .bytes
            .len()
            .checked_add(data.len())
            .filter(|&n| n <= self.limit)
            .ok_or_else(|| Error::new(ErrorKind::StorageFull, "Speicherblocklimit erreicht"))?;
        if next > self.bytes.capacity() {
            let target = self
                .bytes
                .capacity()
                .saturating_mul(2)
                .max(next)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| {
                    Error::new(
                        ErrorKind::OutOfMemory,
                        "Speicherblock kann nicht reserviert werden",
                    )
                })?;
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// The E94 depth payload is opaque here. Prefixes and sizes are fixed-width;
// don't rely on a nested variable-length allocation to detect malformed data.
// A future format can change this version independently from disk/network.
const BATCH_MAGIC: &[u8; 4] = b"DPT1";
const BATCH_HEADER: usize = 8;
const RECORD_HEADER: usize = 28;

/// Stable wire coordinate from the existing PatchKey (hex, x, y). The caller
/// must validate that the key belongs to the frozen PlanetGrid and patch mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileKey {
    pub hex: u32,
    pub x: i16,
    pub y: i16,
}

impl TileKey {
    fn prefix(self, revision: u64, len: u32) -> [u8; 20] {
        let mut out = [0; 20];
        out[..4].copy_from_slice(&self.hex.to_le_bytes());
        out[4..6].copy_from_slice(&self.x.to_le_bytes());
        out[6..8].copy_from_slice(&self.y.to_le_bytes());
        out[8..16].copy_from_slice(&revision.to_le_bytes());
        out[16..20].copy_from_slice(&len.to_le_bytes());
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRecord<'a> {
    pub key: TileKey,
    /// Snapshot-local revision or last-update revision in the current network
    /// epoch. Sequence/rollback semantics are the E103 coordinator's job.
    pub revision: u64,
    pub payload: &'a [u8],
}

fn parse_record(bytes: &[u8], max_tile: usize) -> Result<(TileRecord<'_>, &[u8]), String> {
    let header = bytes
        .get(..RECORD_HEADER)
        .ok_or("Unvollständiger Tiefenkachel-Kopf.")?;
    let key = TileKey {
        hex: u32::from_le_bytes(header[..4].try_into().unwrap()),
        x: i16::from_le_bytes(header[4..6].try_into().unwrap()),
        y: i16::from_le_bytes(header[6..8].try_into().unwrap()),
    };
    let revision = u64::from_le_bytes(header[8..16].try_into().unwrap());
    let len = u32::from_le_bytes(header[16..20].try_into().unwrap()) as usize;
    if len == 0 || len > max_tile {
        return Err("Ungültige Tiefenkachel-Länge.".into());
    }
    let digest = u64::from_le_bytes(header[20..28].try_into().unwrap());
    let end = RECORD_HEADER
        .checked_add(len)
        .ok_or("Tiefenkachel-Länge überläuft.")?;
    let payload = bytes
        .get(RECORD_HEADER..end)
        .ok_or("Abgeschnittene Tiefenkachel.")?;
    if update_checksum(checksum(&header[..20]), payload) != digest {
        return Err("Tiefenkachel-Prüfsumme falsch.".into());
    }
    Ok((
        TileRecord {
            key,
            revision,
            payload,
        },
        &bytes[end..],
    ))
}

/// A fully validated borrowed batch. No per-kachel or declared-count memory
/// allocation. Consume in a *separate* staging store; installation into the
/// active round remains forbidden until profile/geometry/aggregate checks pass.
pub struct TileBatch<'a> {
    count: u32,
    body: &'a [u8],
    max_tile: usize,
}
impl<'a> TileBatch<'a> {
    pub fn decode(bytes: &'a [u8], max_bytes: usize, max_tile: usize) -> Result<Self, String> {
        if bytes.len() < BATCH_HEADER
            || bytes.len() > max_bytes.min(MAX_SAVE_PAYLOAD)
            || !bytes.starts_with(BATCH_MAGIC)
        {
            return Err("Ungültiger Tiefenkachel-Block.".into());
        }
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let body = &bytes[BATCH_HEADER..];
        if count as usize > body.len() / (RECORD_HEADER + 1) {
            return Err("Ungültige Tiefenkachel-Anzahl.".into());
        }
        let mut remain = body;
        let mut last = None;
        for _ in 0..count {
            let (record, rest) = parse_record(remain, max_tile)?;
            if last.is_some_and(|k| k >= record.key) {
                return Err("Doppelte oder unsortierte Tiefenkachel.".into());
            }
            last = Some(record.key);
            remain = rest;
        }
        if !remain.is_empty() {
            return Err("Zusätzliche Daten im Tiefenkachel-Block.".into());
        }
        Ok(Self {
            count,
            body,
            max_tile,
        })
    }
    pub fn count(&self) -> u32 {
        self.count
    }
    pub fn iter(&self) -> impl Iterator<Item = TileRecord<'a>> + '_ {
        let mut remaining = self.body;
        (0..self.count).map(move |_| {
            // Every immutable byte and record was validated in decode().
            // No possible user-supplied record reaches this assertion unparsed.
            let (record, rest) =
                parse_record(remaining, self.max_tile).expect("validated tile batch");
            remaining = rest;
            record
        })
    }
}

pub struct TileWriter {
    data: Vec<u8>,
    limit: usize,
    max_tile: usize,
    count: u32,
    last: Option<TileKey>,
}
impl TileWriter {
    pub fn new(max_bytes: usize, max_tile: usize) -> Result<Self, String> {
        let limit = max_bytes.min(MAX_SAVE_PAYLOAD);
        if limit < BATCH_HEADER || max_tile == 0 {
            return Err("Tiefenkachel-Blocklimit zu klein.".into());
        }
        let mut data = BATCH_MAGIC.to_vec();
        data.extend_from_slice(&0u32.to_le_bytes());
        Ok(Self {
            data,
            limit,
            max_tile,
            count: 0,
            last: None,
        })
    }
    /// Reject before extending the vector. A full network chunk can thus be
    /// flushed by its caller and retried with a fresh writer, no partial write.
    pub fn push(&mut self, record: TileRecord<'_>) -> Result<(), String> {
        if self.last.is_some_and(|k| k >= record.key) {
            return Err("Doppelte oder unsortierte Tiefenkachel.".into());
        }
        let len = record.payload.len();
        if len == 0 || len > self.max_tile || u32::try_from(len).is_err() {
            return Err("Ungültige Tiefenkachel-Länge.".into());
        }
        let added = RECORD_HEADER
            .checked_add(len)
            .ok_or("Tiefenkachel-Länge überläuft.")?;
        if self
            .data
            .len()
            .checked_add(added)
            .is_none_or(|n| n > self.limit)
        {
            return Err("Tiefenkachel-Blocklimit erreicht.".into());
        }
        let count = self.count.checked_add(1).ok_or("Zu viele Tiefenkacheln.")?;
        // Bounded geometric growth instead of an unconstrained Vec doubling.
        // Reserve only up to the supplied frame/whole-save budget (the
        // platform allocator may internally round the actual reservation).
        let next = self.data.len() + added;
        if next > self.data.capacity() {
            let target = self
                .data
                .capacity()
                .saturating_mul(2)
                .max(next)
                .min(self.limit);
            self.data
                .try_reserve_exact(target - self.data.len())
                .map_err(|_| "Nicht genügend Speicher für Tiefenkacheln.")?;
        }
        let prefix = record.key.prefix(record.revision, len as u32);
        let digest = update_checksum(checksum(&prefix), record.payload);
        self.data.extend_from_slice(&prefix);
        self.data.extend_from_slice(&digest.to_le_bytes());
        self.data.extend_from_slice(record.payload);
        self.count = count;
        self.last = Some(record.key);
        Ok(())
    }
    pub fn finish(mut self) -> Vec<u8> {
        self.data[4..8].copy_from_slice(&self.count.to_le_bytes());
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn encoded(version: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Envelope::for_payload(version, payload)
            .unwrap()
            .header()
            .to_vec();
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn bounded_metadata_sink_fails_before_extension() {
        use std::io::Write;
        let mut writer = BoundedVec::new(4);
        writer.write_all(&[1, 2, 3]).unwrap();
        assert!(writer.write_all(&[4, 5]).is_err());
        writer.write_all(&[4]).unwrap();
        assert!(writer.write_all(&[5]).is_err());
        assert_eq!(writer.into_inner(), [1, 2, 3, 4]);
    }

    #[test]
    fn menu_preview_never_reads_payload_even_at_256_mib_limit() {
        struct HeaderOnly {
            bytes: [u8; SAVE_HEADER_BYTES],
            pos: usize,
        }
        impl Read for HeaderOnly {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                // Any accidental body/checksum pass fails the test. Partial
                // header reads also exercise read_exact rather than a single read.
                assert!(self.pos + out.len() <= SAVE_HEADER_BYTES);
                let n = out.len().min(7);
                out[..n].copy_from_slice(&self.bytes[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }
        let file_len = (SAVE_HEADER_BYTES + MAX_SAVE_PAYLOAD) as u64;
        for version in 1..=4 {
            let spec = Envelope {
                version,
                payload_len: MAX_SAVE_PAYLOAD,
                // Deliberately arbitrary, not a verified payload digest.
                digest: 42,
            };
            // Repeated menu entry remains fixed-header-only, independent of
            // saved field count/declared body size and without a World.
            for _ in 0..3 {
                let mut reader = HeaderOnly {
                    bytes: spec.header(),
                    pos: 0,
                };
                assert_eq!(
                    preview_envelope(&mut reader, file_len, &[1, 2, 3, 4]).unwrap(),
                    spec
                );
                assert_eq!(reader.pos, SAVE_HEADER_BYTES);
            }
        }
    }

    #[test]
    fn menu_preview_rejects_malformed_header_versions_and_lengths() {
        let bytes = encoded(4, b"payload");
        let len = bytes.len() as u64;
        for cut in 0..SAVE_HEADER_BYTES {
            assert!(preview_envelope(&mut Cursor::new(&bytes[..cut]), cut as u64, &[4]).is_err());
        }
        let mut bad = bytes.clone();
        bad[0] ^= 1;
        assert!(preview_envelope(&mut Cursor::new(&bad), len, &[4]).is_err());
        bad = bytes.clone();
        bad[8..12].copy_from_slice(&99u32.to_le_bytes());
        assert!(preview_envelope(&mut Cursor::new(&bad), len, &[4]).is_err());
        assert!(preview_envelope(&mut Cursor::new(&bytes), len - 1, &[4]).is_err());
        assert!(preview_envelope(&mut Cursor::new(&bytes), len + 1, &[4]).is_err());
        let oversized = Envelope {
            version: 4,
            payload_len: MAX_SAVE_PAYLOAD + 1,
            digest: 0,
        };
        assert!(
            preview_envelope(
                &mut Cursor::new(oversized.header()),
                (SAVE_HEADER_BYTES + oversized.payload_len) as u64,
                &[4],
            )
            .is_err()
        );
        let empty = encoded(4, b"");
        assert!(preview_envelope(&mut Cursor::new(&empty), empty.len() as u64, &[4]).is_err());
    }

    #[test]
    fn historical_real_files_keep_valid_envelope() {
        let files = [
            (
                1,
                46139,
                include_bytes!("../../tests/fixtures/e102/legacy-v1.eis").as_slice(),
            ),
            (
                2,
                46201,
                include_bytes!("../../tests/fixtures/e102/legacy-v2-radius1000.eis").as_slice(),
            ),
            (
                2,
                40271,
                include_bytes!("../../tests/fixtures/e102/legacy-v2-radius2000.eis").as_slice(),
            ),
            (
                3,
                47219,
                include_bytes!("../../tests/fixtures/e102/legacy-v3.eis").as_slice(),
            ),
        ];
        for (version, len, bytes) in files {
            let preview =
                preview_envelope(&mut Cursor::new(bytes), bytes.len() as u64, &[1, 2, 3, 4])
                    .unwrap();
            let (header, payload) =
                read_envelope(&mut Cursor::new(bytes), bytes.len() as u64, &[1, 2, 3, 4]).unwrap();
            assert_eq!(preview, header);
            assert_eq!(header.version, version);
            assert_eq!(header.payload_len, len);
            assert_eq!(payload, bytes[SAVE_HEADER_BYTES..]);
        }
    }

    #[test]
    fn exact_256_mib_limit_and_early_rejection() {
        let mut header = Envelope {
            version: 4,
            payload_len: MAX_SAVE_PAYLOAD,
            digest: 0,
        }
        .header();
        assert_eq!(
            Envelope::parse(&header, (MAX_SAVE_PAYLOAD + SAVE_HEADER_BYTES) as u64, &[4])
                .unwrap()
                .payload_len,
            MAX_SAVE_PAYLOAD
        );
        header[12..20].copy_from_slice(&((MAX_SAVE_PAYLOAD + 1) as u64).to_le_bytes());
        let mut cursor = Cursor::new(header);
        assert!(
            verify_envelope(
                &mut cursor,
                (MAX_SAVE_PAYLOAD + SAVE_HEADER_BYTES + 1) as u64,
                &[4]
            )
            .is_err()
        );
        assert_eq!(cursor.position(), SAVE_HEADER_BYTES as u64);
        let mut cursor = Cursor::new(encoded(99, b"invalid"));
        assert!(verify_envelope(&mut cursor, (SAVE_HEADER_BYTES + 7) as u64, &[4]).is_err());
        assert_eq!(cursor.position(), SAVE_HEADER_BYTES as u64);
    }

    #[test]
    fn actual_stream_at_256_mib_boundary_uses_bounded_read_buffer() {
        // A virtual all-zero payload behaves like a valid 256 MiB file; no
        // enormous test fixture or Vec. FNV-1a for zero bytes consists only
        // of wrapping multiplication, so its independent digest is fast.
        struct VirtualFile {
            header: [u8; SAVE_HEADER_BYTES],
            len: u64,
            pos: u64,
            max_read: usize,
            read_bytes: u64,
        }
        impl Read for VirtualFile {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                let n = out.len().min(self.len.saturating_sub(self.pos) as usize);
                self.max_read = self.max_read.max(n);
                self.read_bytes += n as u64;
                out[..n].fill(0);
                if self.pos < SAVE_HEADER_BYTES as u64 {
                    let start = self.pos as usize;
                    let head = n.min(SAVE_HEADER_BYTES - start);
                    out[..head].copy_from_slice(&self.header[start..start + head]);
                }
                self.pos += n as u64;
                Ok(n)
            }
        }
        impl Seek for VirtualFile {
            fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
                let next = match p {
                    SeekFrom::Start(n) => i128::from(n),
                    SeekFrom::Current(n) => i128::from(self.pos) + i128::from(n),
                    SeekFrom::End(n) => i128::from(self.len) + i128::from(n),
                };
                self.pos = u64::try_from(next).map_err(|_| std::io::ErrorKind::InvalidInput)?;
                Ok(self.pos)
            }
        }
        let digest = FNV_OFFSET.wrapping_mul(FNV_PRIME.wrapping_pow(MAX_SAVE_PAYLOAD as u32));
        let header = Envelope {
            version: 4,
            payload_len: MAX_SAVE_PAYLOAD,
            digest,
        }
        .header();
        let len = (MAX_SAVE_PAYLOAD + SAVE_HEADER_BYTES) as u64;
        let mut stream = VirtualFile {
            header,
            len,
            pos: 0,
            max_read: 0,
            read_bytes: 0,
        };
        let started = std::time::Instant::now();
        let result = verify_envelope(&mut stream, len, &[4]).unwrap();
        assert_eq!(result.payload_len, MAX_SAVE_PAYLOAD);
        assert_eq!(stream.read_bytes, len);
        assert!(stream.max_read <= 64 << 10);
        println!(
            "E102 verified complete 256 MiB stream in {:.3}s with <=64KiB reads",
            started.elapsed().as_secs_f64()
        );
        // One byte over the cap must never touch its payload.
        stream.header[12..20].copy_from_slice(&((MAX_SAVE_PAYLOAD + 1) as u64).to_le_bytes());
        stream.len += 1;
        stream.read_bytes = 0;
        stream.max_read = 0;
        let len = stream.len;
        assert!(verify_envelope(&mut stream, len, &[4]).is_err());
        assert_eq!(stream.read_bytes, SAVE_HEADER_BYTES as u64);
    }

    #[test]
    fn corrupt_truncated_trailing_and_mismatched_metadata_rejected() {
        let valid = encoded(4, b"volume state");
        assert_eq!(
            read_envelope(&mut Cursor::new(&valid), valid.len() as u64, &[4])
                .unwrap()
                .1,
            b"volume state"
        );
        for cut in 0..valid.len() {
            assert!(read_envelope(&mut Cursor::new(&valid[..cut]), cut as u64, &[4]).is_err());
            assert!(
                read_envelope(&mut Cursor::new(&valid[..cut]), valid.len() as u64, &[4]).is_err()
            );
        }
        let mut bad = valid.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(read_envelope(&mut Cursor::new(&bad), bad.len() as u64, &[4]).is_err());
        bad = valid.clone();
        bad.push(0);
        assert!(read_envelope(&mut Cursor::new(&bad), bad.len() as u64, &[4]).is_err());
        assert!(read_envelope(&mut Cursor::new(&bad), valid.len() as u64, &[4]).is_err());
    }

    fn key(x: i16) -> TileKey {
        TileKey { hex: 7, x, y: -2 }
    }
    #[test]
    fn tile_roundtrip_includes_large_canonical_bound_and_tombstone() {
        let large = vec![37; 54_614];
        let records = [
            TileRecord {
                key: key(-4),
                revision: 3,
                payload: &[1],
            },
            TileRecord {
                key: key(2),
                revision: 99,
                payload: &large,
            },
        ];
        let mut out = TileWriter::new(1 << 20, 54_614).unwrap();
        for record in records {
            out.push(record).unwrap();
        }
        let bytes = out.finish();
        let batch = TileBatch::decode(&bytes, 1 << 20, 54_614).unwrap();
        assert_eq!(batch.count(), 2);
        assert_eq!(batch.iter().collect::<Vec<_>>(), records);
        let empty = TileWriter::new(32, 54_614).unwrap().finish();
        assert_eq!(
            TileBatch::decode(&empty, 32, 54_614)
                .unwrap()
                .iter()
                .count(),
            0
        );
    }
    #[test]
    fn tile_duplicate_bad_count_size_order_and_corruption_are_atomic() {
        let mut out = TileWriter::new(90, 16).unwrap();
        let one = TileRecord {
            key: key(-1),
            revision: 1,
            payload: &[1, 2],
        };
        let two = TileRecord {
            key: key(2),
            revision: 2,
            payload: &[3],
        };
        out.push(one).unwrap();
        assert!(out.push(one).is_err());
        assert!(
            out.push(TileRecord {
                key: key(-2),
                ..one
            })
            .is_err()
        );
        assert!(
            out.push(TileRecord {
                key: key(4),
                payload: &[0; 17],
                ..one
            })
            .is_err()
        );
        out.push(two).unwrap();
        assert!(out.push(TileRecord { key: key(3), ..one }).is_err()); // exceeds max batch
        let bytes = out.finish();
        assert_eq!(
            TileBatch::decode(&bytes, 90, 16)
                .unwrap()
                .iter()
                .collect::<Vec<_>>(),
            [one, two]
        );
        for n in 0..bytes.len() {
            assert!(TileBatch::decode(&bytes[..n], 90, 16).is_err());
        }
        for i in [0, 4, 8, 12, 16, 24, 28, 36, bytes.len() - 1] {
            let mut corrupted = bytes.clone();
            corrupted[i] ^= 0x80;
            assert!(TileBatch::decode(&corrupted, 90, 16).is_err(), "offset {i}");
        }
        let mut bad_count = bytes.clone();
        bad_count[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(TileBatch::decode(&bad_count, 90, 16).is_err());
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(TileBatch::decode(&trailing, 90, 16).is_err());
        assert!(TileBatch::decode(&bytes, bytes.len() - 1, 16).is_err());
        assert!(TileBatch::decode(&bytes, 90, 1).is_err());
    }
}

#[cfg(test)]
mod isolated_envelope_tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn same_v4_payload_but_disjoint_envelope_and_corruption_checks() {
        let body = b"identical validated V4 body example";
        let spec = Envelope::for_payload(4, body).unwrap();
        let official = [spec.header().as_slice(), body].concat();
        let isolated = [spec.header_kind(SaveKind::Isolated).as_slice(), body].concat();
        assert_eq!(&official[8..], &isolated[8..]);
        let len = isolated.len() as u64;
        assert!(preview_envelope(&mut Cursor::new(&isolated), len, &[4]).is_err());
        assert!(read_envelope(&mut Cursor::new(&isolated), len, &[4]).is_err());
        assert!(
            read_envelope_for(&mut Cursor::new(&official), len, &[4], SaveKind::Isolated).is_err()
        );
        assert_eq!(
            read_envelope_for(&mut Cursor::new(&isolated), len, &[4], SaveKind::Isolated).unwrap(),
            (spec, body.to_vec())
        );
        let mut damaged = isolated;
        *damaged.last_mut().unwrap() ^= 1;
        assert!(
            read_envelope_for(&mut Cursor::new(&damaged), len, &[4], SaveKind::Isolated).is_err()
        );
        assert!(
            preview_envelope_for(
                &mut Cursor::new(&damaged),
                len + 1,
                &[4],
                SaveKind::Isolated
            )
            .is_err()
        );
    }
}
