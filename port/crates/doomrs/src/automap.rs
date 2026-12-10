//! The automap: am_map.c (single player).

use crate::cheats::Cheat;
use crate::fixed::{fixed_div, fixed_mul, Fixed, FRACBITS, FRACUNIT};
use crate::input::{Event, EV_KEYDOWN, EV_KEYUP, KEY_DOWNARROW, KEY_LEFTARROW, KEY_RIGHTARROW, KEY_TAB, KEY_UPARROW};
use crate::stbar::Patch;
use crate::tables::{finecosine, ANGLETOFINESHIFT, FINESINE};
use crate::wad::{Wad, WadError};
use crate::world::{World, PW_ALLMAP};

const REDS: i32 = 256 - 5 * 16;
const REDRANGE: i32 = 16;
const GRAYS: i32 = 6 * 16;
const GRAYSRANGE: i32 = 16;
const BROWNS: i32 = 4 * 16;
const YELLOWS: i32 = 256 - 32 + 7;
const GREENS: i32 = 7 * 16;
const WHITE: i32 = 256 - 47;
const BACKGROUND: u8 = 0;
const WALLCOLORS: i32 = REDS;
const WALLRANGE: i32 = REDRANGE;
const TSWALLCOLORS: i32 = GRAYS;
const FDWALLCOLORS: i32 = BROWNS;
const CDWALLCOLORS: i32 = YELLOWS;
const THINGCOLORS: i32 = GREENS;
const SECRETWALLCOLORS: i32 = WALLCOLORS;
const GRIDCOLORS: i32 = GRAYS + GRAYSRANGE / 2;
const XHAIRCOLORS: i32 = GRAYS;

const AM_NUMMARKPOINTS: usize = 10;
/// `(fixed_t) (.2*FRACUNIT)`.
const INITSCALEMTOF: Fixed = 13107;
const F_PANINC: i32 = 4;
/// `(int) (1.02*FRACUNIT)` and `(int) (FRACUNIT/1.02)`.
const M_ZOOMIN: Fixed = 66846;
const M_ZOOMOUT: Fixed = 64250;
const PLAYERRADIUS: Fixed = 16 * FRACUNIT;
const MAPBLOCKUNITS: i32 = 128;

const ML_SECRET: i16 = 32;
const ML_DONTDRAW: i16 = 128;
const ML_MAPPED: i16 = 256;

/// `AM_MSGENTERED` / `AM_MSGEXITED` (st_stuff.h).
pub const AM_MSGHEADER: i32 = ((b'a' as i32) << 24) + ((b'm' as i32) << 16);
pub const AM_MSGENTERED: i32 = AM_MSGHEADER | ((b'e' as i32) << 8);
pub const AM_MSGEXITED: i32 = AM_MSGHEADER | ((b'x' as i32) << 8);

const KEY_MAP_ZOOMIN: i32 = b'=' as i32;
const KEY_MAP_ZOOMOUT: i32 = b'-' as i32;
const KEY_MAP_MAXZOOM: i32 = b'0' as i32;
const KEY_MAP_FOLLOW: i32 = b'f' as i32;
const KEY_MAP_GRID: i32 = b'g' as i32;
const KEY_MAP_MARK: i32 = b'm' as i32;
const KEY_MAP_CLEARMARK: i32 = b'c' as i32;

type MLine = [(Fixed, Fixed); 2];

/// `R` for the arrows: `(8*PLAYERRADIUS)/7`.
const R: Fixed = (8 * PLAYERRADIUS) / 7;

const PLAYER_ARROW: [MLine; 7] = [
    [(-R + R / 8, 0), (R, 0)],    // -----
    [(R, 0), (R - R / 2, R / 4)], // ----->
    [(R, 0), (R - R / 2, -R / 4)],
    [(-R + R / 8, 0), (-R - R / 8, R / 4)], // >---->
    [(-R + R / 8, 0), (-R - R / 8, -R / 4)],
    [(-R + 3 * R / 8, 0), (-R + R / 8, R / 4)], // >>--->
    [(-R + 3 * R / 8, 0), (-R + R / 8, -R / 4)],
];

const CHEAT_PLAYER_ARROW: [MLine; 16] = [
    [(-R + R / 8, 0), (R, 0)],    // -----
    [(R, 0), (R - R / 2, R / 6)], // ----->
    [(R, 0), (R - R / 2, -R / 6)],
    [(-R + R / 8, 0), (-R - R / 8, R / 6)], // >----->
    [(-R + R / 8, 0), (-R - R / 8, -R / 6)],
    [(-R + 3 * R / 8, 0), (-R + R / 8, R / 6)], // >>----->
    [(-R + 3 * R / 8, 0), (-R + R / 8, -R / 6)],
    [(-R / 2, 0), (-R / 2, -R / 6)], // >>-d--->
    [(-R / 2, -R / 6), (-R / 2 + R / 6, -R / 6)],
    [(-R / 2 + R / 6, -R / 6), (-R / 2 + R / 6, R / 4)],
    [(-R / 6, 0), (-R / 6, -R / 6)], // >>-dd-->
    [(-R / 6, -R / 6), (0, -R / 6)],
    [(0, -R / 6), (0, R / 4)],
    [(R / 6, R / 4), (R / 6, -R / 7)], // >>-ddt->
    [(R / 6, -R / 7), (R / 6 + R / 32, -R / 7 - R / 32)],
    [(R / 6 + R / 32, -R / 7 - R / 32), (R / 6 + R / 10, -R / 7)],
];

/// `thintriangle_guy` (R = FRACUNIT; `(fixed_t)(.7*R)` is 45875).
const THINTRIANGLE_GUY: [MLine; 3] =
    [[(-32768, -45875), (FRACUNIT, 0)], [(FRACUNIT, 0), (-32768, 45875)], [(-32768, 45875), (-32768, -45875)]];

/// What `AM_Responder` asks the rest of the game to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmOutcome {
    /// The automap ate the event.
    pub eaten: bool,
    /// `AM_Start` ran (the status bar gets `AM_MSGENTERED`).
    pub started: bool,
    /// `AM_Stop` ran (the status bar gets the `AM_MSGEXITED` event).
    pub stopped: bool,
    /// `viewactive` changed to this.
    pub viewactive: Option<bool>,
}

/// am_map.c's statics.
#[derive(Clone, Debug)]
pub struct Automap {
    cheating: i32,
    grid: bool,
    pub automapactive: bool,
    f_w: i32,
    f_h: i32,
    lightlev: i32,
    amclock: i32,
    m_paninc: (Fixed, Fixed),
    mtof_zoommul: Fixed,
    ftom_zoommul: Fixed,
    m_x: Fixed,
    m_y: Fixed,
    m_x2: Fixed,
    m_y2: Fixed,
    m_w: Fixed,
    m_h: Fixed,
    min_x: Fixed,
    min_y: Fixed,
    max_x: Fixed,
    max_y: Fixed,
    min_scale_mtof: Fixed,
    max_scale_mtof: Fixed,
    old_m_w: Fixed,
    old_m_h: Fixed,
    old_m_x: Fixed,
    old_m_y: Fixed,
    f_oldloc: (Fixed, Fixed),
    scale_mtof: Fixed,
    scale_ftom: Fixed,
    /// `plr`: the player shown.
    plr: usize,
    marknums: Vec<Patch>,
    markpoints: [(Fixed, Fixed); AM_NUMMARKPOINTS],
    markpointnum: usize,
    followplayer: bool,
    cheat_amap: Cheat,
    stopped: bool,
    lastlevel: i32,
    lastepisode: i32,
    bigstate: bool,
}

impl Default for Automap {
    fn default() -> Self {
        Automap {
            cheating: 0,
            grid: false,
            automapactive: false,
            f_w: 0,
            f_h: 0,
            lightlev: 0,
            amclock: 0,
            m_paninc: (0, 0),
            mtof_zoommul: 0,
            ftom_zoommul: 0,
            m_x: 0,
            m_y: 0,
            m_x2: 0,
            m_y2: 0,
            m_w: 0,
            m_h: 0,
            min_x: 0,
            min_y: 0,
            max_x: 0,
            max_y: 0,
            min_scale_mtof: 0,
            max_scale_mtof: 0,
            old_m_w: 0,
            old_m_h: 0,
            old_m_x: 0,
            old_m_y: 0,
            f_oldloc: (0, 0),
            scale_mtof: INITSCALEMTOF,
            scale_ftom: 0,
            plr: 0,
            marknums: Vec::new(),
            markpoints: [(0, 0); AM_NUMMARKPOINTS],
            markpointnum: 0,
            followplayer: true,
            cheat_amap: Cheat::new(b"iddt", 0),
            stopped: true,
            lastlevel: -1,
            lastepisode: -1,
            bigstate: false,
        }
    }
}

impl Automap {
    /// `FTOM`.
    fn ftom(&self, x: i32) -> Fixed {
        fixed_mul(x << 16, self.scale_ftom)
    }

    /// `MTOF`.
    fn mtof(&self, x: Fixed) -> i32 {
        fixed_mul(x, self.scale_mtof) >> 16
    }

    /// `CXMTOF` (`f_x` is 0).
    fn cxmtof(&self, x: Fixed) -> i32 {
        self.mtof(x.wrapping_sub(self.m_x))
    }

    /// `CYMTOF` (`f_y` is 0).
    fn cymtof(&self, y: Fixed) -> i32 {
        self.f_h - self.mtof(y.wrapping_sub(self.m_y))
    }

    /// `AM_activateNewScale`.
    fn activate_new_scale(&mut self) {
        self.m_x = self.m_x.wrapping_add(self.m_w / 2);
        self.m_y = self.m_y.wrapping_add(self.m_h / 2);
        self.m_w = self.ftom(self.f_w);
        self.m_h = self.ftom(self.f_h);
        self.m_x = self.m_x.wrapping_sub(self.m_w / 2);
        self.m_y = self.m_y.wrapping_sub(self.m_h / 2);
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
    }

    /// `AM_saveScaleAndLoc`.
    fn save_scale_and_loc(&mut self) {
        self.old_m_x = self.m_x;
        self.old_m_y = self.m_y;
        self.old_m_w = self.m_w;
        self.old_m_h = self.m_h;
    }

    /// `AM_restoreScaleAndLoc`.
    fn restore_scale_and_loc(&mut self, w: &World) {
        self.m_w = self.old_m_w;
        self.m_h = self.old_m_h;
        if !self.followplayer {
            self.m_x = self.old_m_x;
            self.m_y = self.old_m_y;
        } else {
            let mo = w.mo(w.players[self.plr].mo.expect("player mobj"));
            self.m_x = mo.x.wrapping_sub(self.m_w / 2);
            self.m_y = mo.y.wrapping_sub(self.m_h / 2);
        }
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
        // Change the scaling multipliers
        self.scale_mtof = fixed_div(self.f_w << FRACBITS, self.m_w);
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
    }

    /// `AM_addMark`.
    fn add_mark(&mut self) {
        self.markpoints[self.markpointnum] = (self.m_x.wrapping_add(self.m_w / 2), self.m_y.wrapping_add(self.m_h / 2));
        self.markpointnum = (self.markpointnum + 1) % AM_NUMMARKPOINTS;
    }

    /// `AM_findMinMaxBoundaries`.
    fn find_min_max_boundaries(&mut self, w: &World) {
        self.min_x = i32::MAX;
        self.min_y = i32::MAX;
        self.max_x = -i32::MAX;
        self.max_y = -i32::MAX;
        for v in &w.level.vertexes {
            if v.x < self.min_x {
                self.min_x = v.x;
            } else if v.x > self.max_x {
                self.max_x = v.x;
            }
            if v.y < self.min_y {
                self.min_y = v.y;
            } else if v.y > self.max_y {
                self.max_y = v.y;
            }
        }
        let max_w = self.max_x.wrapping_sub(self.min_x);
        let max_h = self.max_y.wrapping_sub(self.min_y);
        let a = fixed_div(self.f_w << FRACBITS, max_w);
        let b = fixed_div(self.f_h << FRACBITS, max_h);
        self.min_scale_mtof = if a < b { a } else { b };
        self.max_scale_mtof = fixed_div(self.f_h << FRACBITS, 2 * PLAYERRADIUS);
    }

    /// `AM_changeWindowLoc`.
    fn change_window_loc(&mut self) {
        if self.m_paninc.0 != 0 || self.m_paninc.1 != 0 {
            self.followplayer = false;
            self.f_oldloc.0 = i32::MAX;
        }
        self.m_x = self.m_x.wrapping_add(self.m_paninc.0);
        self.m_y = self.m_y.wrapping_add(self.m_paninc.1);
        if self.m_x.wrapping_add(self.m_w / 2) > self.max_x {
            self.m_x = self.max_x.wrapping_sub(self.m_w / 2);
        } else if self.m_x.wrapping_add(self.m_w / 2) < self.min_x {
            self.m_x = self.min_x.wrapping_sub(self.m_w / 2);
        }
        if self.m_y.wrapping_add(self.m_h / 2) > self.max_y {
            self.m_y = self.max_y.wrapping_sub(self.m_h / 2);
        } else if self.m_y.wrapping_add(self.m_h / 2) < self.min_y {
            self.m_y = self.min_y.wrapping_sub(self.m_h / 2);
        }
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
    }

    /// `AM_initVariables` (its `ST_Responder` call is the caller's).
    fn init_variables(&mut self, w: &World) {
        self.automapactive = true;
        self.f_oldloc.0 = i32::MAX;
        self.amclock = 0;
        self.lightlev = 0;
        self.m_paninc = (0, 0);
        self.ftom_zoommul = FRACUNIT;
        self.mtof_zoommul = FRACUNIT;
        self.m_w = self.ftom(self.f_w);
        self.m_h = self.ftom(self.f_h);
        // find player to center on initially
        self.plr = if w.playeringame[w.consoleplayer] {
            w.consoleplayer
        } else {
            (0..w.playeringame.len()).find(|&i| w.playeringame[i]).unwrap_or(0)
        };
        let mo = w.mo(w.players[self.plr].mo.expect("player mobj"));
        self.m_x = mo.x.wrapping_sub(self.m_w / 2);
        self.m_y = mo.y.wrapping_sub(self.m_h / 2);
        self.change_window_loc();
        // for saving & restoring
        self.old_m_x = self.m_x;
        self.old_m_y = self.m_y;
        self.old_m_w = self.m_w;
        self.old_m_h = self.m_h;
    }

    /// `AM_clearMarks`.
    fn clear_marks(&mut self) {
        for m in self.markpoints.iter_mut() {
            m.0 = -1; // means empty
        }
        self.markpointnum = 0;
    }

    /// `AM_LevelInit`.
    fn level_init(&mut self, w: &World) {
        self.f_w = 320;
        self.f_h = 200 - 32;
        self.clear_marks();
        self.find_min_max_boundaries(w);
        // (int) (0.7*FRACUNIT)
        self.scale_mtof = fixed_div(self.min_scale_mtof, 45875);
        if self.scale_mtof > self.max_scale_mtof {
            self.scale_mtof = self.min_scale_mtof;
        }
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
    }

    /// `AM_Stop` (the caller sends the status bar its event).
    pub fn stop(&mut self) {
        self.automapactive = false;
        self.stopped = true;
    }

    /// `AM_Start`. Returns whether it stopped a running automap first.
    pub fn start(&mut self, w: &World, wad: &mut Wad) -> Result<bool, WadError> {
        let mut was_running = false;
        if !self.stopped {
            self.stop();
            was_running = true;
        }
        self.stopped = false;
        if self.lastlevel != w.gamemap || self.lastepisode != w.gameepisode {
            self.level_init(w);
            self.lastlevel = w.gamemap;
            self.lastepisode = w.gameepisode;
        }
        self.init_variables(w);
        // AM_loadPics
        self.marknums.clear();
        for i in 0..10 {
            self.marknums.push(Patch::load(wad, format!("AMMNUM{i}").as_bytes())?);
        }
        Ok(was_running)
    }

    /// `AM_minOutWindowScale`.
    fn min_out_window_scale(&mut self) {
        self.scale_mtof = self.min_scale_mtof;
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        self.activate_new_scale();
    }

    /// `AM_maxOutWindowScale`.
    fn max_out_window_scale(&mut self) {
        self.scale_mtof = self.max_scale_mtof;
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        self.activate_new_scale();
    }

    /// `AM_Responder`.
    pub fn responder(&mut self, w: &mut World, wad: &mut Wad, ev: &Event) -> Result<AmOutcome, WadError> {
        let mut out = AmOutcome::default();
        if !self.automapactive {
            if ev.kind == EV_KEYDOWN && ev.data1 == KEY_TAB {
                out.stopped = self.start(w, wad)?;
                out.started = true;
                out.viewactive = Some(false);
                out.eaten = true;
            }
        } else if ev.kind == EV_KEYDOWN {
            let mut rc = true;
            let key = ev.data1;
            let plr = self.plr;
            let mut msg = |s: String| w.players[plr].message = Some(s);
            if key == KEY_RIGHTARROW {
                // pan right
                if !self.followplayer {
                    self.m_paninc.0 = self.ftom(F_PANINC);
                } else {
                    rc = false;
                }
            } else if key == KEY_LEFTARROW {
                // pan left
                if !self.followplayer {
                    self.m_paninc.0 = -self.ftom(F_PANINC);
                } else {
                    rc = false;
                }
            } else if key == KEY_UPARROW {
                // pan up
                if !self.followplayer {
                    self.m_paninc.1 = self.ftom(F_PANINC);
                } else {
                    rc = false;
                }
            } else if key == KEY_DOWNARROW {
                // pan down
                if !self.followplayer {
                    self.m_paninc.1 = -self.ftom(F_PANINC);
                } else {
                    rc = false;
                }
            } else if key == KEY_MAP_ZOOMOUT {
                self.mtof_zoommul = M_ZOOMOUT;
                self.ftom_zoommul = M_ZOOMIN;
            } else if key == KEY_MAP_ZOOMIN {
                self.mtof_zoommul = M_ZOOMIN;
                self.ftom_zoommul = M_ZOOMOUT;
            } else if key == KEY_TAB {
                self.bigstate = false;
                out.viewactive = Some(true);
                self.stop();
                out.stopped = true;
            } else if key == KEY_MAP_MAXZOOM {
                self.bigstate = !self.bigstate;
                if self.bigstate {
                    self.save_scale_and_loc();
                    self.min_out_window_scale();
                } else {
                    // (needs the world: done below)
                }
            } else if key == KEY_MAP_FOLLOW {
                self.followplayer = !self.followplayer;
                self.f_oldloc.0 = i32::MAX;
                msg(if self.followplayer { "Follow Mode ON" } else { "Follow Mode OFF" }.to_string());
            } else if key == KEY_MAP_GRID {
                self.grid = !self.grid;
                msg(if self.grid { "Grid ON" } else { "Grid OFF" }.to_string());
            } else if key == KEY_MAP_MARK {
                msg(format!("Marked Spot {}", self.markpointnum));
                self.add_mark();
            } else if key == KEY_MAP_CLEARMARK {
                self.clear_marks();
                msg("All Marks Cleared".to_string());
            } else {
                rc = false;
            }
            if key == KEY_MAP_MAXZOOM && !self.bigstate {
                self.restore_scale_and_loc(w);
            }
            if w.deathmatch == 0 && self.cheat_amap.check(ev.data2) {
                rc = false;
                self.cheating = (self.cheating + 1) % 3;
            }
            out.eaten = rc;
        } else if ev.kind == EV_KEYUP {
            let key = ev.data1;
            if key == KEY_RIGHTARROW || key == KEY_LEFTARROW {
                if !self.followplayer {
                    self.m_paninc.0 = 0;
                }
            } else if key == KEY_UPARROW || key == KEY_DOWNARROW {
                if !self.followplayer {
                    self.m_paninc.1 = 0;
                }
            } else if key == KEY_MAP_ZOOMOUT || key == KEY_MAP_ZOOMIN {
                self.mtof_zoommul = FRACUNIT;
                self.ftom_zoommul = FRACUNIT;
            }
        }
        Ok(out)
    }

    /// `AM_changeWindowScale`.
    fn change_window_scale(&mut self) {
        // Change the scaling multipliers
        self.scale_mtof = fixed_mul(self.scale_mtof, self.mtof_zoommul);
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        if self.scale_mtof < self.min_scale_mtof {
            self.min_out_window_scale();
        } else if self.scale_mtof > self.max_scale_mtof {
            self.max_out_window_scale();
        } else {
            self.activate_new_scale();
        }
    }

    /// `AM_doFollowPlayer`.
    fn do_follow_player(&mut self, w: &World) {
        let mo = w.mo(w.players[self.plr].mo.expect("player mobj"));
        if self.f_oldloc.0 != mo.x || self.f_oldloc.1 != mo.y {
            self.m_x = self.ftom(self.mtof(mo.x)).wrapping_sub(self.m_w / 2);
            self.m_y = self.ftom(self.mtof(mo.y)).wrapping_sub(self.m_h / 2);
            self.m_x2 = self.m_x.wrapping_add(self.m_w);
            self.m_y2 = self.m_y.wrapping_add(self.m_h);
            self.f_oldloc = (mo.x, mo.y);
        }
    }

    /// `AM_Ticker`.
    pub fn ticker(&mut self, w: &World) {
        if !self.automapactive {
            return;
        }
        self.amclock += 1;
        if self.followplayer {
            self.do_follow_player(w);
        }
        // Change the zoom if necessary
        if self.ftom_zoommul != FRACUNIT {
            self.change_window_scale();
        }
        // Change x,y location
        if self.m_paninc.0 != 0 || self.m_paninc.1 != 0 {
            self.change_window_loc();
        }
    }

    /// `AM_clipMline`: the line in frame buffer coordinates, if visible.
    fn clip_mline(&self, ml: &MLine) -> Option<[(i32, i32); 2]> {
        const LEFT: i32 = 1;
        const RIGHT: i32 = 2;
        const BOTTOM: i32 = 4;
        const TOP: i32 = 8;
        let (f_w, f_h) = (self.f_w, self.f_h);
        let outcode = |mx: i32, my: i32| {
            let mut oc = 0;
            if my < 0 {
                oc |= TOP;
            } else if my >= f_h {
                oc |= BOTTOM;
            }
            if mx < 0 {
                oc |= LEFT;
            } else if mx >= f_w {
                oc |= RIGHT;
            }
            oc
        };
        let (a, b) = (ml[0], ml[1]);
        let mut outcode1 = 0;
        let mut outcode2 = 0;
        // do trivial rejects and outcodes
        if a.1 > self.m_y2 {
            outcode1 = TOP;
        } else if a.1 < self.m_y {
            outcode1 = BOTTOM;
        }
        if b.1 > self.m_y2 {
            outcode2 = TOP;
        } else if b.1 < self.m_y {
            outcode2 = BOTTOM;
        }
        if outcode1 & outcode2 != 0 {
            return None; // trivially outside
        }
        if a.0 < self.m_x {
            outcode1 |= LEFT;
        } else if a.0 > self.m_x2 {
            outcode1 |= RIGHT;
        }
        if b.0 < self.m_x {
            outcode2 |= LEFT;
        } else if b.0 > self.m_x2 {
            outcode2 |= RIGHT;
        }
        if outcode1 & outcode2 != 0 {
            return None; // trivially outside
        }
        // transform to frame-buffer coordinates.
        let mut fa = (self.cxmtof(a.0), self.cymtof(a.1));
        let mut fb = (self.cxmtof(b.0), self.cymtof(b.1));
        outcode1 = outcode(fa.0, fa.1);
        outcode2 = outcode(fb.0, fb.1);
        if outcode1 & outcode2 != 0 {
            return None;
        }
        while outcode1 | outcode2 != 0 {
            // may be partially inside box
            // find an outside point
            let outside = if outcode1 != 0 { outcode1 } else { outcode2 };
            // clip to each side
            let tmp = if outside & TOP != 0 {
                let dy = fa.1.wrapping_sub(fb.1);
                let dx = fb.0.wrapping_sub(fa.0);
                (fa.0.wrapping_add(dx.wrapping_mul(fa.1).wrapping_div(dy)), 0)
            } else if outside & BOTTOM != 0 {
                let dy = fa.1.wrapping_sub(fb.1);
                let dx = fb.0.wrapping_sub(fa.0);
                (fa.0.wrapping_add(dx.wrapping_mul(fa.1.wrapping_sub(f_h)).wrapping_div(dy)), f_h - 1)
            } else if outside & RIGHT != 0 {
                let dy = fb.1.wrapping_sub(fa.1);
                let dx = fb.0.wrapping_sub(fa.0);
                (f_w - 1, fa.1.wrapping_add(dy.wrapping_mul(f_w - 1 - fa.0).wrapping_div(dx)))
            } else if outside & LEFT != 0 {
                let dy = fb.1.wrapping_sub(fa.1);
                let dx = fb.0.wrapping_sub(fa.0);
                (0, fa.1.wrapping_add(dy.wrapping_mul(fa.0.wrapping_neg()).wrapping_div(dx)))
            } else {
                (0, 0)
            };
            if outside == outcode1 {
                fa = tmp;
                outcode1 = outcode(fa.0, fa.1);
            } else {
                fb = tmp;
                outcode2 = outcode(fb.0, fb.1);
            }
            if outcode1 & outcode2 != 0 {
                return None; // trivially outside
            }
        }
        Some([fa, fb])
    }

    /// `AM_drawFline`: Bresenham.
    fn draw_fline(&self, fb: &mut [u8], fl: [(i32, i32); 2], color: i32) {
        let (a, b) = (fl[0], fl[1]);
        let (f_w, f_h) = (self.f_w, self.f_h);
        if a.0 < 0 || a.0 >= f_w || a.1 < 0 || a.1 >= f_h || b.0 < 0 || b.0 >= f_w || b.1 < 0 || b.1 >= f_h {
            return;
        }
        let mut putdot = |x: i32, y: i32| fb[(y * f_w + x) as usize] = color as u8;
        let dx = b.0 - a.0;
        let ax = 2 * dx.abs();
        let sx = if dx < 0 { -1 } else { 1 };
        let dy = b.1 - a.1;
        let ay = 2 * dy.abs();
        let sy = if dy < 0 { -1 } else { 1 };
        let (mut x, mut y) = a;
        if ax > ay {
            let mut d = ay - ax / 2;
            loop {
                putdot(x, y);
                if x == b.0 {
                    return;
                }
                if d >= 0 {
                    y += sy;
                    d -= ax;
                }
                x += sx;
                d += ay;
            }
        } else {
            let mut d = ax - ay / 2;
            loop {
                putdot(x, y);
                if y == b.1 {
                    return;
                }
                if d >= 0 {
                    x += sx;
                    d -= ay;
                }
                y += sy;
                d += ax;
            }
        }
    }

    /// `AM_drawMline`.
    fn draw_mline(&self, fb: &mut [u8], ml: &MLine, color: i32) {
        if let Some(fl) = self.clip_mline(ml) {
            self.draw_fline(fb, fl, color);
        }
    }

    /// `AM_drawGrid`.
    fn draw_grid(&self, fb: &mut [u8], w: &World, color: i32) {
        let unit = MAPBLOCKUNITS << FRACBITS;
        // Figure out start of vertical gridlines
        let mut start = self.m_x;
        let r = start.wrapping_sub(w.level.bmaporgx) % unit;
        if r != 0 {
            start = start.wrapping_add(unit - r);
        }
        let end = self.m_x.wrapping_add(self.m_w);
        // draw vertical gridlines
        let mut x = start;
        while x < end {
            self.draw_mline(fb, &[(x, self.m_y), (x, self.m_y.wrapping_add(self.m_h))], color);
            x = x.wrapping_add(unit);
        }
        // Figure out start of horizontal gridlines
        let mut start = self.m_y;
        let r = start.wrapping_sub(w.level.bmaporgy) % unit;
        if r != 0 {
            start = start.wrapping_add(unit - r);
        }
        let end = self.m_y.wrapping_add(self.m_h);
        // draw horizontal gridlines
        let mut y = start;
        while y < end {
            self.draw_mline(fb, &[(self.m_x, y), (self.m_x.wrapping_add(self.m_w), y)], color);
            y = y.wrapping_add(unit);
        }
    }

    /// `AM_drawWalls`.
    fn draw_walls(&self, fb: &mut [u8], w: &World) {
        let lv = &w.level;
        for line in &lv.lines {
            let (v1, v2) = (&lv.vertexes[line.v1], &lv.vertexes[line.v2]);
            let l: MLine = [(v1.x, v1.y), (v2.x, v2.y)];
            let cheating = self.cheating != 0;
            if cheating || line.flags & ML_MAPPED != 0 {
                if line.flags & ML_DONTDRAW != 0 && !cheating {
                    continue;
                }
                match line.backsector {
                    None => self.draw_mline(fb, &l, WALLCOLORS + self.lightlev),
                    Some(back) => {
                        let front = line.frontsector.unwrap_or(0);
                        let (bs, fs) = (&lv.sectors[back], &lv.sectors[front]);
                        if line.special == 39 {
                            // teleporters
                            self.draw_mline(fb, &l, WALLCOLORS + WALLRANGE / 2);
                        } else if line.flags & ML_SECRET != 0 {
                            // secret door
                            if cheating {
                                self.draw_mline(fb, &l, SECRETWALLCOLORS + self.lightlev);
                            } else {
                                self.draw_mline(fb, &l, WALLCOLORS + self.lightlev);
                            }
                        } else if bs.floorheight != fs.floorheight {
                            // floor level change
                            self.draw_mline(fb, &l, FDWALLCOLORS + self.lightlev);
                        } else if bs.ceilingheight != fs.ceilingheight {
                            // ceiling level change
                            self.draw_mline(fb, &l, CDWALLCOLORS + self.lightlev);
                        } else if cheating {
                            self.draw_mline(fb, &l, TSWALLCOLORS + self.lightlev);
                        }
                    }
                }
            } else if w.players[self.plr].powers[PW_ALLMAP] != 0 && line.flags & ML_DONTDRAW == 0 {
                self.draw_mline(fb, &l, GRAYS + 3);
            }
        }
    }

    /// `AM_rotate`.
    fn rotate(x: &mut Fixed, y: &mut Fixed, a: u32) {
        let i = (a >> ANGLETOFINESHIFT) as usize;
        let tmpx = fixed_mul(*x, finecosine(i)).wrapping_sub(fixed_mul(*y, FINESINE[i]));
        *y = fixed_mul(*x, FINESINE[i]).wrapping_add(fixed_mul(*y, finecosine(i)));
        *x = tmpx;
    }

    /// `AM_drawLineCharacter`.
    #[allow(clippy::too_many_arguments)]
    fn draw_line_character(
        &self,
        fb: &mut [u8],
        lineguy: &[MLine],
        scale: Fixed,
        angle: u32,
        color: i32,
        x: Fixed,
        y: Fixed,
    ) {
        for g in lineguy {
            let mut l = *g;
            for p in l.iter_mut() {
                if scale != 0 {
                    p.0 = fixed_mul(scale, p.0);
                    p.1 = fixed_mul(scale, p.1);
                }
                if angle != 0 {
                    Self::rotate(&mut p.0, &mut p.1, angle);
                }
                p.0 = p.0.wrapping_add(x);
                p.1 = p.1.wrapping_add(y);
            }
            self.draw_mline(fb, &l, color);
        }
    }

    /// `AM_drawPlayers` (single player).
    fn draw_players(&self, fb: &mut [u8], w: &World) {
        let mo = w.mo(w.players[self.plr].mo.expect("player mobj"));
        let arrow: &[MLine] = if self.cheating != 0 { &CHEAT_PLAYER_ARROW } else { &PLAYER_ARROW };
        self.draw_line_character(fb, arrow, 0, mo.angle, WHITE, mo.x, mo.y);
    }

    /// `AM_drawThings`.
    fn draw_things(&self, fb: &mut [u8], w: &World, colors: i32) {
        for s in &w.level.sectors {
            let mut t = s.thinglist;
            while let Some(id) = t {
                let m = w.mo(id);
                self.draw_line_character(
                    fb,
                    &THINTRIANGLE_GUY,
                    16 << FRACBITS,
                    m.angle,
                    colors + self.lightlev,
                    m.x,
                    m.y,
                );
                t = m.snext;
            }
        }
    }

    /// `AM_drawMarks`.
    fn draw_marks(&self, fb: &mut [u8]) -> Result<(), WadError> {
        for (i, m) in self.markpoints.iter().enumerate() {
            if m.0 != -1 {
                let (wd, h) = (5, 6); // because something's wrong with the wad, i guess
                let fx = self.cxmtof(m.0);
                let fy = self.cymtof(m.1);
                if fx >= 0 && fx <= self.f_w - wd && fy >= 0 && fy <= self.f_h - h {
                    self.marknums[i].draw(fb, fx, fy)?;
                }
            }
        }
        Ok(())
    }

    /// `AM_Drawer` on the 320x200 screen.
    pub fn drawer(&self, fb: &mut [u8], w: &World) -> Result<(), WadError> {
        if !self.automapactive {
            return Ok(());
        }
        // AM_clearFB
        for b in fb.iter_mut().take((self.f_w * self.f_h) as usize) {
            *b = BACKGROUND;
        }
        if self.grid {
            self.draw_grid(fb, w, GRIDCOLORS);
        }
        self.draw_walls(fb, w);
        self.draw_players(fb, w);
        if self.cheating == 2 {
            self.draw_things(fb, w, THINGCOLORS);
        }
        // AM_drawCrosshair
        fb[((self.f_w * (self.f_h + 1)) / 2) as usize] = XHAIRCOLORS as u8;
        self.draw_marks(fb)
    }
}
