//! `level` mode, geometry only: the section lines of `dump_level` in
//! ref/harness/dg_harness.c from `vertexes` to `reject`.
//!
//! The state line needs the game started and things spawned, which the
//! port does not do yet, so this runs only with `--partial` and the mode
//! still reports itself unimplemented otherwise (see main.rs).

use doomrs::level::{map_lump_name, Level};
use doomrs::rdata::RenderData;
use doomrs::wad::Wad;

use crate::script::Script;
use crate::wadmode::Stop;

/// `atoi`.
fn atoi(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && crate::script::is_space(s[i]) {
        i += 1;
    }
    let neg = i < s.len() && s[i] == b'-';
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        i += 1;
    }
    let mut v: i32 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        v = v.wrapping_mul(10).wrapping_add(i32::from(s[i] - b'0'));
        i += 1;
    }
    if neg {
        v.wrapping_neg()
    } else {
        v
    }
}

/// The episode and map `-warp` selects, as D_DoomMain reads it (1, 1
/// without -warp).
fn warp(args: &[Vec<u8>], commercial: bool) -> (i32, i32) {
    // M_CheckParmWithArgs("-warp", 1): the last argument can't be it.
    let n = args.len();
    let Some(p) = (0..n.saturating_sub(1)).find(|&i| args[i].eq_ignore_ascii_case(b"-warp")) else {
        return (1, 1);
    };
    if commercial {
        (1, atoi(&args[p + 1]))
    } else {
        let e = i32::from(args[p + 1].first().copied().unwrap_or(0)) - i32::from(b'0');
        let m = if p + 2 < n { i32::from(args[p + 2].first().copied().unwrap_or(0)) - i32::from(b'0') } else { 1 };
        (e, m)
    }
}

/// Writes the geometry lines of the level the script warps to.
pub fn run(sc: &Script, out: &mut Vec<u8>, full: &mut Option<Vec<u8>>) -> Result<(), Stop> {
    let mut wad = Wad::new();
    if !wad.add_file(&sc.wadpath)? {
        return Err(Stop::Die("cannot open iwad"));
    }
    wad.generate_hash_table();
    let rd = RenderData::init(&mut wad)?;
    // Freedoom 2 is a commercial (Doom II) IWAD; it has MAP01.
    let commercial = wad.check_num_for_name(b"MAP01") >= 0;
    let (episode, map) = warp(&sc.args, commercial);
    let lumpnum = wad.get_num_for_name(&map_lump_name(commercial, episode, map))?;
    let level = Level::load(&mut wad, &rd, lumpnum)?;
    out.extend_from_slice(level.dump_lines().as_bytes());
    if let Some(f) = full.as_mut() {
        for (label, _, text) in level.dump_sections() {
            f.extend_from_slice(format!("=== {label}\n").as_bytes());
            f.extend_from_slice(text.as_bytes());
        }
    }
    Ok(())
}
