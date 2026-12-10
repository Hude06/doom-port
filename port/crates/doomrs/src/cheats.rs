//! Cheat codes: m_cheat.c and the cheats of `ST_Responder` (st_stuff.c).
//! The automap's `iddt` lives with the automap.

use crate::game::Game;
use crate::input::{Event, EV_KEYDOWN};
use crate::sounds;
use crate::wad::WadError;
use crate::world::{
    GameMode, GameVersion, CF_GODMODE, CF_NOCLIP, NUMAMMO, NUMCARDS, NUMWEAPONS, PW_INVULNERABILITY, PW_STRENGTH,
    SK_NIGHTMARE,
};

/// `cheatseq_t`.
#[derive(Clone, Debug)]
pub struct Cheat {
    sequence: &'static [u8],
    parameter_chars: usize,
    chars_read: usize,
    param_chars_read: usize,
    parameter_buf: [u8; 5],
}

impl Cheat {
    pub const fn new(sequence: &'static [u8], parameter_chars: usize) -> Cheat {
        Cheat { sequence, parameter_chars, chars_read: 0, param_chars_read: 0, parameter_buf: [0; 5] }
    }

    /// `cht_CheckCheat` (`key` is a C `char`).
    pub fn check(&mut self, key: i32) -> bool {
        let key = key as u8;
        if self.chars_read < self.sequence.len() {
            // still reading characters from the cheat code
            // and verifying.  reset back to the beginning
            // if a key is wrong
            if key == self.sequence[self.chars_read] {
                self.chars_read += 1;
            } else {
                self.chars_read = 0;
            }
            self.param_chars_read = 0;
        } else if self.param_chars_read < self.parameter_chars {
            // we have passed the end of the cheat sequence and are
            // entering parameters now
            self.parameter_buf[self.param_chars_read] = key;
            self.param_chars_read += 1;
        }
        if self.chars_read >= self.sequence.len() && self.param_chars_read >= self.parameter_chars {
            self.chars_read = 0;
            self.param_chars_read = 0;
            return true;
        }
        // cheat not matched yet
        false
    }

    /// `cht_GetParam`.
    pub fn param(&self) -> [u8; 2] {
        [self.parameter_buf[0], self.parameter_buf[1]]
    }
}

/// The status bar's cheats.
#[derive(Clone, Debug)]
pub struct Cheats {
    mus: Cheat,
    god: Cheat,
    ammo: Cheat,
    ammonokey: Cheat,
    noclip: Cheat,
    commercial_noclip: Cheat,
    powerup: [Cheat; 7],
    choppers: Cheat,
    clev: Cheat,
    mypos: Cheat,
}

impl Default for Cheats {
    fn default() -> Self {
        Cheats {
            mus: Cheat::new(b"idmus", 2),
            god: Cheat::new(b"iddqd", 0),
            ammo: Cheat::new(b"idkfa", 0),
            ammonokey: Cheat::new(b"idfa", 0),
            noclip: Cheat::new(b"idspispopd", 0),
            commercial_noclip: Cheat::new(b"idclip", 0),
            powerup: [
                Cheat::new(b"idbeholdv", 0),
                Cheat::new(b"idbeholds", 0),
                Cheat::new(b"idbeholdi", 0),
                Cheat::new(b"idbeholdr", 0),
                Cheat::new(b"idbeholda", 0),
                Cheat::new(b"idbeholdl", 0),
                Cheat::new(b"idbehold", 0),
            ],
            choppers: Cheat::new(b"idchoppers", 0),
            clev: Cheat::new(b"idclev", 2),
            mypos: Cheat::new(b"idmypos", 0),
        }
    }
}

fn msg(g: &mut Game, s: &str) {
    let cp = g.world.consoleplayer;
    g.world.players[cp].message = Some(s.to_string());
}

impl Cheats {
    /// The key-down part of `ST_Responder`. It never eats the event.
    pub fn responder(&mut self, g: &mut Game, ev: &Event) -> Result<bool, WadError> {
        if ev.kind != EV_KEYDOWN {
            return Ok(false);
        }
        let key = ev.data2;
        let cp = g.world.consoleplayer;
        // 'dqd' cheat for toggleable god mode
        if !g.world.netgame && g.world.gameskill != SK_NIGHTMARE {
            if self.god.check(key) {
                let p = &mut g.world.players[cp];
                p.cheats ^= CF_GODMODE;
                if p.cheats & CF_GODMODE != 0 {
                    p.health = 100;
                    if let Some(mo) = p.mo {
                        g.world.mo_mut(mo).health = 100;
                    }
                    msg(g, "Degreelessness Mode On");
                } else {
                    msg(g, "Degreelessness Mode Off");
                }
            } else if self.ammonokey.check(key) {
                // 'fa' cheat for killer fucking arsenal
                let p = &mut g.world.players[cp];
                p.armorpoints = 200;
                p.armortype = 2;
                p.weaponowned = [1; NUMWEAPONS];
                for i in 0..NUMAMMO {
                    p.ammo[i] = p.maxammo[i];
                }
                msg(g, "Ammo (no keys) Added");
            } else if self.ammo.check(key) {
                // 'kfa' cheat for key full ammo
                let p = &mut g.world.players[cp];
                p.armorpoints = 200;
                p.armortype = 2;
                p.weaponowned = [1; NUMWEAPONS];
                for i in 0..NUMAMMO {
                    p.ammo[i] = p.maxammo[i];
                }
                p.cards = [1; NUMCARDS];
                msg(g, "Very Happy Ammo Added");
            } else if self.mus.check(key) {
                // 'mus' cheat for changing music
                msg(g, "Music Change");
                let buf = self.mus.param();
                let (d0, d1) = (i32::from(buf[0] as i8), i32::from(buf[1] as i8));
                if g.world.gamemode == GameMode::Commercial || g.world.gameversion < GameVersion::Ultimate {
                    let musnum = sounds::MUS_RUNNIN + (d0 - 48) * 10 + d1 - 48 - 1;
                    if (d0 - 48) * 10 + d1 - 48 > 35 {
                        msg(g, "IMPOSSIBLE SELECTION");
                    } else {
                        g.change_music(musnum, true)?;
                    }
                } else {
                    let musnum = sounds::MUS_E1M1 + (d0 - 49) * 9 + (d1 - 49);
                    if (d0 - 49) * 9 + d1 - 49 > 31 {
                        msg(g, "IMPOSSIBLE SELECTION");
                    } else {
                        g.change_music(musnum, true)?;
                    }
                }
            } else if (g.world.gamemode != GameMode::Commercial && self.noclip.check(key))
                || (g.world.gamemode == GameMode::Commercial && self.commercial_noclip.check(key))
            {
                // Noclip cheat. For Doom 1, use the idspipsopd cheat;
                // for all others, use idclip
                let p = &mut g.world.players[cp];
                p.cheats ^= CF_NOCLIP;
                if p.cheats & CF_NOCLIP != 0 {
                    msg(g, "No Clipping Mode ON");
                } else {
                    msg(g, "No Clipping Mode OFF");
                }
            }
            // 'behold?' power-up cheats
            for i in 0..6 {
                if self.powerup[i].check(key) {
                    if g.world.players[cp].powers[i] == 0 {
                        g.world.give_power(cp, i);
                    } else if i != PW_STRENGTH {
                        g.world.players[cp].powers[i] = 1;
                    } else {
                        g.world.players[cp].powers[i] = 0;
                    }
                    msg(g, "Power-up Toggled");
                }
            }
            if self.powerup[6].check(key) {
                // 'behold' power-up menu
                msg(g, "inVuln, Str, Inviso, Rad, Allmap, or Lite-amp");
            } else if self.choppers.check(key) {
                // 'choppers' invulnerability & chainsaw
                let p = &mut g.world.players[cp];
                p.weaponowned[7] = 1;
                p.powers[PW_INVULNERABILITY] = 1;
                msg(g, "... doesn't suck - GM");
            } else if self.mypos.check(key) {
                // 'mypos' for player position
                let mo = g.world.players[cp].mo.expect("player mobj");
                let m = g.world.mo(mo);
                let s = format!("ang=0x{:x};x,y=(0x{:x},0x{:x})", m.angle, m.x as u32, m.y as u32);
                // static char buf[ST_MSGWIDTH]: 51 characters at most
                let s: String = s.chars().take(51).collect();
                msg(g, &s);
            }
        }
        // 'clev' change-level cheat
        if !g.world.netgame && self.clev.check(key) {
            g.world.missing("idclev (G_DeferedInitNew)");
        }
        Ok(false)
    }
}
