//! Level geometry: the map lumps `P_SetupLevel` of p_setup.c loads, from
//! the blockmap to the reject table, and `P_GroupLines`.
//!
//! Pointers of the original become indices into the level's vectors.
//! Things and specials are not spawned here.

use std::fmt::Write as _;

use crate::fixed::{fixed_div, Fixed, FRACBITS};
use crate::rdata::RenderData;
use crate::trace::Fnv64;
use crate::wad::{Wad, WadError};

/// Offsets of a map's lumps from its marker lump (`ML_*` of doomdata.h).
pub const ML_THINGS: i32 = 1;
pub const ML_LINEDEFS: i32 = 2;
pub const ML_SIDEDEFS: i32 = 3;
pub const ML_VERTEXES: i32 = 4;
pub const ML_SEGS: i32 = 5;
pub const ML_SSECTORS: i32 = 6;
pub const ML_NODES: i32 = 7;
pub const ML_SECTORS: i32 = 8;
pub const ML_REJECT: i32 = 9;
pub const ML_BLOCKMAP: i32 = 10;

/// `ML_TWOSIDED` of doomdata.h.
pub const ML_TWOSIDED: i16 = 4;

/// `BOXTOP`, `BOXBOTTOM`, `BOXLEFT`, `BOXRIGHT` of m_bbox.h.
pub const BOXTOP: usize = 0;
pub const BOXBOTTOM: usize = 1;
pub const BOXLEFT: usize = 2;
pub const BOXRIGHT: usize = 3;

/// `MAPBLOCKSHIFT` and `MAXRADIUS` of p_local.h.
pub const MAPBLOCKSHIFT: i32 = FRACBITS + 7;
pub const MAXRADIUS: Fixed = 32 << FRACBITS;

/// `slopetype_t` of r_defs.h.
pub const ST_HORIZONTAL: i32 = 0;
pub const ST_VERTICAL: i32 = 1;
pub const ST_POSITIVE: i32 = 2;
pub const ST_NEGATIVE: i32 = 3;

/// A sector reference as the original's pointers can hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecRef {
    /// `NULL`.
    None,
    /// `&sectors[i]`.
    Sector(usize),
    /// `GetSectorAtNullAddress()`: a two-sided line whose other side is
    /// out of range.
    NullAddress,
}

impl SecRef {
    fn of(i: Option<usize>) -> SecRef {
        i.map_or(SecRef::None, SecRef::Sector)
    }

    /// `SEC(p)` of dg_harness.c for references into `sectors`.
    pub fn index(self) -> i32 {
        match self {
            SecRef::None => -1,
            SecRef::Sector(i) => i as i32,
            // A pointer outside `sectors`: what the original prints
            // depends on its memory layout.
            SecRef::NullAddress => i32::MIN,
        }
    }

    pub fn sector(self) -> Option<usize> {
        match self {
            SecRef::Sector(i) => Some(i),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vertex {
    pub x: Fixed,
    pub y: Fixed,
}

/// `sector_t`, the parts the level loader fills.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sector {
    pub floorheight: Fixed,
    pub ceilingheight: Fixed,
    pub floorpic: i16,
    pub ceilingpic: i16,
    pub lightlevel: i16,
    pub special: i16,
    pub tag: i16,
    pub blockbox: [i32; 4],
    /// `soundorg.x`, `soundorg.y`.
    pub soundorg: (Fixed, Fixed),
    /// `lines[linecount]`: indices into `Level::lines`.
    pub lines: Vec<usize>,
}

/// `side_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Side {
    pub textureoffset: Fixed,
    pub rowoffset: Fixed,
    pub toptexture: i16,
    pub bottomtexture: i16,
    pub midtexture: i16,
    pub sector: usize,
}

/// `line_t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub v1: usize,
    pub v2: usize,
    pub dx: Fixed,
    pub dy: Fixed,
    pub flags: i16,
    pub special: i16,
    pub tag: i16,
    pub sidenum: [i16; 2],
    pub bbox: [Fixed; 4],
    pub slopetype: i32,
    pub frontsector: Option<usize>,
    pub backsector: Option<usize>,
}

/// `seg_t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    pub v1: usize,
    pub v2: usize,
    pub offset: Fixed,
    pub angle: u32,
    pub sidedef: usize,
    pub linedef: usize,
    pub frontsector: usize,
    pub backsector: SecRef,
}

/// `subsector_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Subsector {
    pub sector: usize,
    pub numlines: i16,
    pub firstline: i16,
}

/// `node_t`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub x: Fixed,
    pub y: Fixed,
    pub dx: Fixed,
    pub dy: Fixed,
    pub bbox: [[Fixed; 4]; 2],
    pub children: [u16; 2],
}

/// Everything the map lumps define.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub vertexes: Vec<Vertex>,
    pub sectors: Vec<Sector>,
    pub sides: Vec<Side>,
    pub lines: Vec<Line>,
    pub segs: Vec<Seg>,
    pub subsectors: Vec<Subsector>,
    pub nodes: Vec<Node>,
    /// `blockmaplump`, byte-swapped; `blockmap` is `blockmaplump[4..]`.
    pub blockmaplump: Vec<i16>,
    pub bmaporgx: Fixed,
    pub bmaporgy: Fixed,
    pub bmapwidth: i32,
    pub bmapheight: i32,
    /// `rejectmatrix`, at least `(numsectors^2 + 7) / 8` bytes.
    pub rejectmatrix: Vec<u8>,
    /// `totallines` of P_GroupLines.
    pub totallines: i32,
}

/// The map's marker lump name: `MAPxx` for a commercial IWAD, `ExMy`
/// otherwise (P_SetupLevel).
pub fn map_lump_name(commercial: bool, episode: i32, map: i32) -> Vec<u8> {
    if commercial {
        if map < 10 {
            format!("map0{map}").into_bytes()
        } else {
            format!("map{map}").into_bytes()
        }
    } else {
        vec![b'E', b'0'.wrapping_add(episode as u8), b'M', b'0'.wrapping_add(map as u8)]
    }
}

fn short(d: &[u8], i: usize) -> i16 {
    i16::from_le_bytes([d.get(i).copied().unwrap_or(0), d.get(i + 1).copied().unwrap_or(0)])
}

fn name8(d: &[u8], i: usize) -> [u8; 8] {
    let mut n = [0u8; 8];
    for (k, c) in n.iter_mut().enumerate() {
        *c = d.get(i + k).copied().unwrap_or(0);
    }
    n
}

fn shl(v: i16) -> Fixed {
    i32::from(v) << FRACBITS
}

/// An index taken from the map data; a negative one is out of range.
fn idx(v: i16, len: usize, what: &str) -> Result<usize, WadError> {
    if v >= 0 && (v as usize) < len {
        Ok(v as usize)
    } else {
        Err(WadError(format!("level: {what} index {v} out of range ({len})")))
    }
}

/// `M_ClearBox`.
fn clear_box() -> [Fixed; 4] {
    let mut b = [0; 4];
    b[BOXTOP] = i32::MIN;
    b[BOXRIGHT] = i32::MIN;
    b[BOXBOTTOM] = i32::MAX;
    b[BOXLEFT] = i32::MAX;
    b
}

/// `M_AddToBox`.
fn add_to_box(b: &mut [Fixed; 4], x: Fixed, y: Fixed) {
    if x < b[BOXLEFT] {
        b[BOXLEFT] = x;
    } else if x > b[BOXRIGHT] {
        b[BOXRIGHT] = x;
    }
    if y < b[BOXBOTTOM] {
        b[BOXBOTTOM] = y;
    } else if y > b[BOXTOP] {
        b[BOXTOP] = y;
    }
}

impl Level {
    /// The map loading part of `P_SetupLevel`, in its order: blockmap,
    /// vertexes, sectors, sidedefs, linedefs, subsectors, nodes, segs,
    /// P_GroupLines, reject. `lumpnum` is the map's marker lump.
    pub fn load(wad: &mut Wad, rd: &RenderData, lumpnum: i32) -> Result<Level, WadError> {
        let mut l = Level::default();
        l.load_blockmap(wad, lumpnum + ML_BLOCKMAP)?;
        l.load_vertexes(wad, lumpnum + ML_VERTEXES)?;
        l.load_sectors(wad, rd, lumpnum + ML_SECTORS)?;
        l.load_sidedefs(wad, rd, lumpnum + ML_SIDEDEFS)?;
        l.load_linedefs(wad, lumpnum + ML_LINEDEFS)?;
        l.load_subsectors(wad, lumpnum + ML_SSECTORS)?;
        l.load_nodes(wad, lumpnum + ML_NODES)?;
        l.load_segs(wad, lumpnum + ML_SEGS)?;
        l.group_lines()?;
        l.load_reject(wad, lumpnum + ML_REJECT)?;
        Ok(l)
    }

    fn lump(wad: &mut Wad, lump: i32) -> Result<(usize, Vec<u8>), WadError> {
        let len = wad.lump_length(lump as u32)?;
        let d = wad.cache_lump_num(lump)?.to_vec();
        Ok((len.max(0) as usize, d))
    }

    /// `P_LoadBlockMap`.
    fn load_blockmap(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.blockmaplump = (0..len / 2).map(|i| short(&d, 2 * i)).collect();
        let g = |i: usize| self.blockmaplump.get(i).copied().unwrap_or(0);
        self.bmaporgx = shl(g(0));
        self.bmaporgy = shl(g(1));
        self.bmapwidth = i32::from(g(2));
        self.bmapheight = i32::from(g(3));
        Ok(())
    }

    /// `P_LoadVertexes`.
    fn load_vertexes(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.vertexes = (0..len / 4).map(|i| Vertex { x: shl(short(&d, 4 * i)), y: shl(short(&d, 4 * i + 2)) }).collect();
        Ok(())
    }

    /// `P_LoadSectors`.
    fn load_sectors(&mut self, wad: &mut Wad, rd: &RenderData, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.sectors = Vec::with_capacity(len / 26);
        for i in 0..len / 26 {
            let o = 26 * i;
            self.sectors.push(Sector {
                floorheight: shl(short(&d, o)),
                ceilingheight: shl(short(&d, o + 2)),
                floorpic: rd.flat_num_for_name(wad, &name8(&d, o + 4))? as i16,
                ceilingpic: rd.flat_num_for_name(wad, &name8(&d, o + 12))? as i16,
                lightlevel: short(&d, o + 20),
                special: short(&d, o + 22),
                tag: short(&d, o + 24),
                ..Sector::default()
            });
        }
        Ok(())
    }

    /// `P_LoadSideDefs`.
    fn load_sidedefs(&mut self, wad: &mut Wad, rd: &RenderData, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.sides = Vec::with_capacity(len / 30);
        for i in 0..len / 30 {
            let o = 30 * i;
            self.sides.push(Side {
                textureoffset: shl(short(&d, o)),
                rowoffset: shl(short(&d, o + 2)),
                toptexture: rd.texture_num_for_name(&name8(&d, o + 4))? as i16,
                bottomtexture: rd.texture_num_for_name(&name8(&d, o + 12))? as i16,
                midtexture: rd.texture_num_for_name(&name8(&d, o + 20))? as i16,
                sector: idx(short(&d, o + 28), self.sectors.len(), "sidedef sector")?,
            });
        }
        Ok(())
    }

    /// `P_LoadLineDefs`.
    fn load_linedefs(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.lines = Vec::with_capacity(len / 14);
        for i in 0..len / 14 {
            let o = 14 * i;
            let v1 = idx(short(&d, o), self.vertexes.len(), "linedef vertex")?;
            let v2 = idx(short(&d, o + 2), self.vertexes.len(), "linedef vertex")?;
            let (a, b) = (self.vertexes[v1], self.vertexes[v2]);
            let dx = b.x.wrapping_sub(a.x);
            let dy = b.y.wrapping_sub(a.y);
            let slopetype = if dx == 0 {
                ST_VERTICAL
            } else if dy == 0 {
                ST_HORIZONTAL
            } else if fixed_div(dy, dx) > 0 {
                ST_POSITIVE
            } else {
                ST_NEGATIVE
            };
            let mut bbox = [0; 4];
            if a.x < b.x {
                bbox[BOXLEFT] = a.x;
                bbox[BOXRIGHT] = b.x;
            } else {
                bbox[BOXLEFT] = b.x;
                bbox[BOXRIGHT] = a.x;
            }
            if a.y < b.y {
                bbox[BOXBOTTOM] = a.y;
                bbox[BOXTOP] = b.y;
            } else {
                bbox[BOXBOTTOM] = b.y;
                bbox[BOXTOP] = a.y;
            }
            let sidenum = [short(&d, o + 10), short(&d, o + 12)];
            let side_sector = |s: i16| -> Result<Option<usize>, WadError> {
                if s == -1 {
                    Ok(None)
                } else {
                    Ok(Some(self.sides[idx(s, self.sides.len(), "linedef side")?].sector))
                }
            };
            let frontsector = side_sector(sidenum[0])?;
            let backsector = side_sector(sidenum[1])?;
            self.lines.push(Line {
                v1,
                v2,
                dx,
                dy,
                flags: short(&d, o + 4),
                special: short(&d, o + 6),
                tag: short(&d, o + 8),
                sidenum,
                bbox,
                slopetype,
                frontsector,
                backsector,
            });
        }
        Ok(())
    }

    /// `P_LoadSubsectors`.
    fn load_subsectors(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.subsectors = (0..len / 4)
            .map(|i| Subsector { sector: 0, numlines: short(&d, 4 * i), firstline: short(&d, 4 * i + 2) })
            .collect();
        Ok(())
    }

    /// `P_LoadNodes`.
    fn load_nodes(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.nodes = Vec::with_capacity(len / 28);
        for i in 0..len / 28 {
            let o = 28 * i;
            let mut n = Node {
                x: shl(short(&d, o)),
                y: shl(short(&d, o + 2)),
                dx: shl(short(&d, o + 4)),
                dy: shl(short(&d, o + 6)),
                ..Node::default()
            };
            for j in 0..2 {
                n.children[j] = short(&d, o + 24 + 2 * j) as u16;
                for k in 0..4 {
                    n.bbox[j][k] = shl(short(&d, o + 8 + 8 * j + 2 * k));
                }
            }
            self.nodes.push(n);
        }
        Ok(())
    }

    /// `P_LoadSegs`.
    fn load_segs(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let (len, d) = Self::lump(wad, lump)?;
        self.segs = Vec::with_capacity(len / 12);
        for i in 0..len / 12 {
            let o = 12 * i;
            let v1 = idx(short(&d, o), self.vertexes.len(), "seg vertex")?;
            let v2 = idx(short(&d, o + 2), self.vertexes.len(), "seg vertex")?;
            let linedef = idx(short(&d, o + 6), self.lines.len(), "seg linedef")?;
            let ldef = self.lines[linedef];
            let side = short(&d, o + 8);
            let sidenum = ldef.sidenum[idx(side, 2, "seg side")?];
            let sidedef = idx(sidenum, self.sides.len(), "seg sidedef")?;
            let backsector = if ldef.flags & ML_TWOSIDED != 0 {
                let other = i32::from(ldef.sidenum[(side ^ 1) as usize]);
                if other < 0 || other >= self.sides.len() as i32 {
                    SecRef::NullAddress
                } else {
                    SecRef::Sector(self.sides[other as usize].sector)
                }
            } else {
                SecRef::None
            };
            self.segs.push(Seg {
                v1,
                v2,
                angle: (i32::from(short(&d, o + 4)) << 16) as u32,
                offset: i32::from(short(&d, o + 10)) << 16,
                sidedef,
                linedef,
                frontsector: self.sides[sidedef].sector,
                backsector,
            });
        }
        Ok(())
    }

    /// `P_GroupLines`.
    fn group_lines(&mut self) -> Result<(), WadError> {
        for ss in &mut self.subsectors {
            let seg = idx(ss.firstline, self.segs.len(), "subsector firstline")?;
            ss.sector = self.sides[self.segs[seg].sidedef].sector;
        }

        self.totallines = 0;
        for (i, li) in self.lines.iter().enumerate() {
            self.totallines += 1;
            let Some(front) = li.frontsector else {
                return Err(WadError(format!("level: line {i} has no front sector")));
            };
            self.sectors[front].lines.push(i);
            if let Some(back) = li.backsector {
                if back != front {
                    self.totallines += 1;
                    self.sectors[back].lines.push(i);
                }
            }
        }

        for s in &mut self.sectors {
            let mut bbox = clear_box();
            for &li in &s.lines {
                let l = &self.lines[li];
                let (a, b) = (self.vertexes[l.v1], self.vertexes[l.v2]);
                add_to_box(&mut bbox, a.x, a.y);
                add_to_box(&mut bbox, b.x, b.y);
            }
            s.soundorg = (
                bbox[BOXRIGHT].wrapping_add(bbox[BOXLEFT]) / 2,
                bbox[BOXTOP].wrapping_add(bbox[BOXBOTTOM]) / 2,
            );
            let block = bbox[BOXTOP].wrapping_sub(self.bmaporgy).wrapping_add(MAXRADIUS) >> MAPBLOCKSHIFT;
            s.blockbox[BOXTOP] = if block >= self.bmapheight { self.bmapheight - 1 } else { block };
            let block = bbox[BOXBOTTOM].wrapping_sub(self.bmaporgy).wrapping_sub(MAXRADIUS) >> MAPBLOCKSHIFT;
            s.blockbox[BOXBOTTOM] = block.max(0);
            let block = bbox[BOXRIGHT].wrapping_sub(self.bmaporgx).wrapping_add(MAXRADIUS) >> MAPBLOCKSHIFT;
            s.blockbox[BOXRIGHT] = if block >= self.bmapwidth { self.bmapwidth - 1 } else { block };
            let block = bbox[BOXLEFT].wrapping_sub(self.bmaporgx).wrapping_sub(MAXRADIUS) >> MAPBLOCKSHIFT;
            s.blockbox[BOXLEFT] = block.max(0);
        }
        Ok(())
    }

    /// `P_LoadReject`, with `PadRejectArray` for a short lump.
    fn load_reject(&mut self, wad: &mut Wad, lump: i32) -> Result<(), WadError> {
        let ns = self.sectors.len();
        let minlength = (ns * ns + 7) / 8;
        let (len, d) = Self::lump(wad, lump)?;
        let mut m = d[..len.min(d.len())].to_vec();
        if len < minlength {
            m.resize(minlength, 0);
            let padlen = minlength - len;
            let size = ((self.totallines as u32).wrapping_mul(4).wrapping_add(3) & !3).wrapping_add(24);
            let rejectpad: [u32; 4] = [size, 0, 50, 0x1d4a11];
            for i in 0..padlen.min(16) {
                m[len + i] = (rejectpad[i / 4] >> ((i % 4) * 8)) as u8;
            }
            // memset(array + 16, 0xf00, ...) stores the low byte, 0.
            for b in m.iter_mut().skip(len + 16) {
                *b = 0;
            }
        }
        self.rejectmatrix = m;
        Ok(())
    }

    /// The section lines of `dump_level` in dg_harness.c before the
    /// state line: `(label, count, text)` for each hashed section.
    pub fn dump_sections(&self) -> Vec<(&'static str, usize, String)> {
        let mut out = Vec::new();

        let mut t = String::new();
        for v in &self.vertexes {
            let _ = writeln!(t, "{} {}", v.x, v.y);
        }
        out.push(("vertexes", self.vertexes.len(), t));

        let mut t = String::new();
        for s in &self.sectors {
            let _ = write!(
                t,
                "{} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                s.floorheight,
                s.ceilingheight,
                s.floorpic,
                s.ceilingpic,
                s.lightlevel,
                s.special,
                s.tag,
                s.lines.len(),
                s.blockbox[0],
                s.blockbox[1],
                s.blockbox[2],
                s.blockbox[3],
                s.soundorg.0,
                s.soundorg.1
            );
            for l in &s.lines {
                let _ = write!(t, " {l}");
            }
            t.push('\n');
        }
        out.push(("sectors", self.sectors.len(), t));

        let mut t = String::new();
        for s in &self.sides {
            let _ = writeln!(
                t,
                "{} {} {} {} {} {}",
                s.textureoffset, s.rowoffset, s.toptexture, s.bottomtexture, s.midtexture, s.sector
            );
        }
        out.push(("sides", self.sides.len(), t));

        let mut t = String::new();
        for l in &self.lines {
            let _ = writeln!(
                t,
                "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                l.v1,
                l.v2,
                l.dx,
                l.dy,
                l.flags,
                l.special,
                l.tag,
                l.sidenum[0],
                l.sidenum[1],
                l.bbox[0],
                l.bbox[1],
                l.bbox[2],
                l.bbox[3],
                l.slopetype,
                SecRef::of(l.frontsector).index(),
                SecRef::of(l.backsector).index()
            );
        }
        out.push(("lines", self.lines.len(), t));

        let mut t = String::new();
        for s in &self.segs {
            let _ = writeln!(
                t,
                "{} {} {} {} {} {} {} {}",
                s.v1,
                s.v2,
                s.offset,
                s.angle,
                s.sidedef,
                s.linedef,
                s.frontsector,
                s.backsector.index()
            );
        }
        out.push(("segs", self.segs.len(), t));

        let mut t = String::new();
        for s in &self.subsectors {
            let _ = writeln!(t, "{} {} {}", s.sector, s.numlines, s.firstline);
        }
        out.push(("subsectors", self.subsectors.len(), t));

        let mut t = String::new();
        for n in &self.nodes {
            let _ = write!(t, "{} {} {} {}", n.x, n.y, n.dx, n.dy);
            for j in 0..2 {
                for k in 0..4 {
                    let _ = write!(t, " {}", n.bbox[j][k]);
                }
            }
            let _ = writeln!(t, " {} {}", n.children[0], n.children[1]);
        }
        out.push(("nodes", self.nodes.len(), t));

        let mut t = String::new();
        let _ = writeln!(t, "{} {} {} {}", self.bmaporgx, self.bmaporgy, self.bmapwidth, self.bmapheight);
        let nblocks = (self.bmapwidth.wrapping_mul(self.bmapheight)).max(0) as usize;
        let g = |i: i64| -> i16 {
            if i < 0 {
                0
            } else {
                self.blockmaplump.get(i as usize).copied().unwrap_or(-1)
            }
        };
        for i in 0..nblocks {
            let _ = write!(t, "{i}:");
            let mut p = i64::from(g(4 + i as i64));
            loop {
                let v = g(p);
                if v == -1 {
                    break;
                }
                let _ = write!(t, " {v}");
                p += 1;
            }
            t.push('\n');
        }
        out.push(("blockmap", nblocks, t));
        out
    }

    /// The trace lines `dump_level` writes before the state line.
    pub fn dump_lines(&self) -> String {
        let mut s = String::new();
        for (label, count, text) in self.dump_sections() {
            let _ = writeln!(s, "{label} {count} {:016x}", Fnv64::hash(text.as_bytes()));
        }
        let n = (self.sectors.len() * self.sectors.len() + 7) / 8;
        let mut h = Fnv64::new();
        h.update(&self.rejectmatrix[..n.min(self.rejectmatrix.len())]);
        let _ = writeln!(s, "reject {n} {:016x}", h.0);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes() {
        let mut b = clear_box();
        add_to_box(&mut b, 5, 7);
        // The first point only sets left and bottom (else-if), as in m_bbox.c.
        assert_eq!(b, [i32::MIN, 7, 5, i32::MIN]);
        add_to_box(&mut b, 9, 9);
        assert_eq!(b, [9, 7, 5, 9]);
    }

    /// Loads a map of an IWAD in ref/wads and returns its trace lines.
    fn dump(iwad: &str, commercial: bool, episode: i32, map: i32) -> String {
        let path = format!("{}/../../../ref/wads/{iwad}", env!("CARGO_MANIFEST_DIR"));
        let mut wad = Wad::new();
        assert!(wad.add_file(path.as_bytes()).unwrap());
        wad.generate_hash_table();
        let rd = RenderData::init(&mut wad).unwrap();
        let lump = wad.get_num_for_name(&map_lump_name(commercial, episode, map)).unwrap();
        Level::load(&mut wad, &rd, lump).unwrap().dump_lines()
    }

    /// The sections the game leaves alone after loading, as
    /// ref/build/doomref writes them for `-warp 1 1` and `-warp 1`.
    #[test]
    fn reference_sections() {
        let e1m1 = dump("freedoom1.wad", false, 1, 1);
        for want in [
            "vertexes 1196 3df628b8638bc124",
            "segs 2057 400f3bd81584add7",
            "subsectors 682 2e6b4b20ee83d520",
            "nodes 681 70175fac79fd6090",
            "blockmap 864 c0394eda74abc939",
            "reject 4141 1274cd81777a0bf2",
        ] {
            assert!(e1m1.lines().any(|l| l == want), "E1M1: {want}\n{e1m1}");
        }
        let map01 = dump("freedoom2.wad", true, 1, 1);
        for want in [
            "vertexes 1189 38a181b65eb5f709",
            "segs 2233 cb8cb4c805013eec",
            "subsectors 698 ffec84de78ec6a62",
            "nodes 697 56c53321a40b5015",
            "blockmap 540 344a14f80367b1b2",
            "reject 5566 06df8cebb128cd05",
        ] {
            assert!(map01.lines().any(|l| l == want), "MAP01: {want}\n{map01}");
        }
    }

    #[test]
    fn lump_names() {
        assert_eq!(map_lump_name(true, 1, 7), b"map07");
        assert_eq!(map_lump_name(true, 1, 12), b"map12");
        assert_eq!(map_lump_name(false, 2, 3), b"E2M3");
    }
}
