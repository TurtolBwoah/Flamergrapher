use std::fmt;
use std::io::Read;

use crate::varint;
use crate::{Node, Profile};

pub const MAGIC: &[u8; 4] = b"FLMG";
pub const VERSION: u8 = 1;
const FLAG_ZSTD: u8 = 1;
const FLAG_DIFF: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    None,
    Zstd,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NotAFlamegraph,
    UnsupportedVersion(u8),
    Corrupt(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotAFlamegraph => write!(f, "not a .flamegraph file (bad magic)"),
            Error::UnsupportedVersion(v) => write!(f, "unsupported .flamegraph version {v} (this build reads {VERSION})"),
            Error::Corrupt(what) => write!(f, "corrupt .flamegraph file: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// Encodes with zstd compression (the default for files on disk).
pub fn encode(p: &Profile) -> Vec<u8> {
    encode_with(p, Compression::Zstd)
}

pub fn encode_with(p: &Profile, c: Compression) -> Vec<u8> {
    let mut body = Vec::with_capacity(p.nodes.len() * 8 + 64);
    let put_str = |out: &mut Vec<u8>, s: &str| {
        varint::put(out, s.len() as u64);
        out.extend_from_slice(s.as_bytes());
    };
    varint::put(&mut body, p.strings.len().saturating_sub(1) as u64);
    for s in p.strings.iter().skip(1) {
        put_str(&mut body, s);
    }
    put_str(&mut body, &p.title);
    varint::put(&mut body, p.wall_ns.map_or(0, |w| w.saturating_add(1)));
    varint::put(&mut body, p.categories.len() as u64);
    for &c in &p.categories {
        varint::put(&mut body, u64::from(c));
    }
    varint::put(&mut body, p.nodes.len() as u64);
    for (i, n) in p.nodes.iter().enumerate() {
        let kids = p.children(i).count() as u64;
        for v in [u64::from(n.name), u64::from(n.detail), u64::from(n.category), n.time, n.steps, kids] {
            varint::put(&mut body, v);
        }
        if p.is_diff {
            varint::put(&mut body, n.before_time);
            varint::put(&mut body, n.before_steps);
        }
    }

    let mut flags = if p.is_diff { FLAG_DIFF } else { 0 };
    let mut out = Vec::with_capacity(body.len() / 2 + 8);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    match c {
        Compression::None => {
            out.push(flags);
            out.extend_from_slice(&body);
        }
        Compression::Zstd => {
            flags |= FLAG_ZSTD;
            out.push(flags);
            out.extend(ruzstd::encoding::compress_to_vec(&body[..], ruzstd::encoding::CompressionLevel::Fastest));
        }
    }
    out
}

pub fn decode(bytes: &[u8]) -> Result<Profile, Error> {
    if bytes.len() < 6 || &bytes[..4] != MAGIC {
        return Err(Error::NotAFlamegraph);
    }
    if bytes[4] != VERSION {
        return Err(Error::UnsupportedVersion(bytes[4]));
    }
    let flags = bytes[5];
    if flags & !(FLAG_ZSTD | FLAG_DIFF) != 0 {
        return Err(Error::Corrupt("unknown flags"));
    }
    let owned;
    let body: &[u8] = if flags & FLAG_ZSTD != 0 {
        let mut src = &bytes[6..];
        let mut dec = ruzstd::decoding::StreamingDecoder::new(&mut src).map_err(|_| Error::Corrupt("bad zstd frame"))?;
        let mut v = Vec::with_capacity(bytes.len() * 4);
        dec.read_to_end(&mut v).map_err(|_| Error::Corrupt("bad zstd data"))?;
        owned = v;
        &owned
    } else {
        &bytes[6..]
    };
    parse_body(body, flags & FLAG_DIFF != 0)
}

fn parse_body(b: &[u8], is_diff: bool) -> Result<Profile, Error> {
    let mut pos = 0usize;

    fn get(b: &[u8], pos: &mut usize, what: &'static str) -> Result<u64, Error> {
        varint::get(b, pos).ok_or(Error::Corrupt(what))
    }
    fn get_str(b: &[u8], pos: &mut usize) -> Result<String, Error> {
        let len = get(b, pos, "string length")? as usize;
        let end = pos.checked_add(len).filter(|&e| e <= b.len()).ok_or(Error::Corrupt("string past end"))?;
        let s = std::str::from_utf8(&b[*pos..end]).map_err(|_| Error::Corrupt("string is not UTF-8"))?;
        *pos = end;
        Ok(s.to_string())
    }

    let count = get(b, &mut pos, "string count")? as usize;
    if count > b.len() {
        return Err(Error::Corrupt("string count too large"));
    }
    let mut strings = Vec::with_capacity(count + 1);
    strings.push(String::new());
    for _ in 0..count {
        strings.push(get_str(b, &mut pos)?);
    }
    let title = get_str(b, &mut pos)?;
    let wall = get(b, &mut pos, "wall time")?;
    let ncat = get(b, &mut pos, "category count")? as usize;
    if ncat > b.len() {
        return Err(Error::Corrupt("category count too large"));
    }
    let mut categories = Vec::with_capacity(ncat);
    for _ in 0..ncat {
        let s = get(b, &mut pos, "category")?;
        if s as usize >= strings.len() {
            return Err(Error::Corrupt("category string out of range"));
        }
        categories.push(s as u32);
    }
    let nnodes = get(b, &mut pos, "node count")? as usize;
    if nnodes == 0 || nnodes > b.len() / 6 + 1 {
        return Err(Error::Corrupt("bad node count"));
    }
    let mut nodes: Vec<Node> = Vec::with_capacity(nnodes);
    // Open ancestors: (node index, children still to read).
    let mut open: Vec<(usize, u64)> = Vec::new();
    for i in 0..nnodes {
        let name = get(b, &mut pos, "node name")?;
        let detail = get(b, &mut pos, "node detail")?;
        let category = get(b, &mut pos, "node category")?;
        let time = get(b, &mut pos, "node time")?;
        let steps = get(b, &mut pos, "node steps")?;
        let kids = get(b, &mut pos, "node children")?;
        let (before_time, before_steps) = if is_diff {
            (get(b, &mut pos, "before time")?, get(b, &mut pos, "before steps")?)
        } else {
            (0, 0)
        };
        if name as usize >= strings.len() || detail as usize >= strings.len() {
            return Err(Error::Corrupt("node string out of range"));
        }
        if category as usize > categories.len() {
            return Err(Error::Corrupt("node category out of range"));
        }
        let (parent, depth) = match open.last_mut() {
            Some((p, left)) => {
                *left -= 1;
                (*p as u32, nodes[*p].depth + 1)
            }
            None if i == 0 => (0, 0),
            None => return Err(Error::Corrupt("more than one root")),
        };
        nodes.push(Node {
            name: name as u32,
            detail: detail as u32,
            category: category as u32,
            time,
            steps,
            before_time,
            before_steps,
            depth,
            parent,
            end: 0,
        });
        if kids > (nnodes - i) as u64 {
            return Err(Error::Corrupt("child count too large"));
        }
        open.push((i, kids));
        while let Some(&(p, 0)) = open.last() {
            nodes[p].end = (i + 1) as u32;
            open.pop();
        }
    }
    if !open.is_empty() {
        return Err(Error::Corrupt("tree ends early"));
    }
    if pos != b.len() {
        return Err(Error::Corrupt("trailing bytes"));
    }
    Ok(Profile {
        title,
        wall_ns: wall.checked_sub(1),
        strings,
        categories,
        nodes,
        is_diff,
    })
}
