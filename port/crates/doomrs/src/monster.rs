//! Monster thinking and attacks: the rest of p_enemy.c (A_Chase and the
//! movement it uses, every monster attack, the arch-vile, the pain
//! elemental, the boss brain).

use crate::angle::point_to_angle2;
use crate::fixed::{fixed_mul, Fixed, FRACUNIT};
use crate::info::{self, Action};
use crate::level::{MAPBLOCKSHIFT, MAXRADIUS};
use crate::map::MISSILERANGE;
use crate::maputl::aprox_distance;
use crate::sounds;
use crate::tables::{ANG180, ANG270, ANG90, ANGLETOFINESHIFT, FINEANGLES, FINESINE};
use crate::world::*;

const DI_EAST: i32 = 0;
const DI_SOUTHEAST: i32 = 7;
const DI_NODIR: i32 = 8;
const OPPOSITE: [i32; 9] = [4, 5, 6, 7, 0, 1, 2, 3, DI_NODIR];
const DIAGS: [i32; 4] = [3, 1, 5, 7];
const XSPEED: [Fixed; 8] = [FRACUNIT, 47000, 0, -47000, -FRACUNIT, -47000, 0, 47000];
const YSPEED: [Fixed; 8] = [0, 47000, FRACUNIT, 47000, 0, -47000, -FRACUNIT, -47000];
const TRACEANGLE: u32 = 0xc00_0000;
const FATSPREAD: u32 = ANG90 / 8;
const SKULLSPEED: Fixed = 20 * FRACUNIT;
const SK_EASY: i32 = 1;
const SK_NIGHTMARE: i32 = 4;

fn finecosine(i: usize) -> Fixed {
    FINESINE[i + FINEANGLES / 4]
}

fn finesine(i: usize) -> Fixed {
    FINESINE[i]
}

/// `P_SubstNullMobj`'s dummy, as the coordinates and flags a missile aims at.
#[derive(Clone, Copy)]
pub(crate) struct Aim {
    pub x: Fixed,
    pub y: Fixed,
    pub z: Fixed,
    pub flags: i32,
}

impl World {
    /// A mobj that is in the thinker list and still thinking.
    fn live_mobjs(&self) -> impl Iterator<Item = (usize, &Mobj)> {
        self.thinkers.iter().enumerate().filter_map(|(id, t)| match &t.kind {
            ThinkerKind::Mobj(m) if !t.removed && !t.freed => Some((id, &**m)),
            _ => None,
        })
    }

    fn aim_of(&self, target: Option<usize>) -> Aim {
        match target {
            Some(t) => {
                let m = self.mo(t);
                Aim { x: m.x, y: m.y, z: m.z, flags: m.flags }
            }
            None => Aim { x: 0, y: 0, z: 0, flags: 0 },
        }
    }

    /// The monster actions `mobj_action` does not handle itself.
    pub(crate) fn monster_action(&mut self, action: Action, id: usize) {
        match action {
            Action::Chase => self.a_chase(id),
            Action::FaceTarget => self.a_face_target(id),
            Action::PosAttack => self.a_pos_attack(id),
            Action::SPosAttack => self.a_spos_attack(id),
            Action::CPosAttack => self.a_cpos_attack(id),
            Action::CPosRefire => self.a_monster_refire(id, 40),
            Action::SpidRefire => self.a_monster_refire(id, 10),
            Action::BspiAttack => self.a_missile_attack(id, info::MT_ARACHPLAZ),
            Action::CyberAttack => self.a_missile_attack(id, info::MT_ROCKET),
            Action::TroopAttack => self.a_troop_attack(id),
            Action::SargAttack => self.a_sarg_attack(id),
            Action::HeadAttack => self.a_head_attack(id),
            Action::BruisAttack => self.a_bruis_attack(id),
            Action::SkelMissile => self.a_skel_missile(id),
            Action::Tracer => self.a_tracer(id),
            Action::SkelWhoosh => {
                if self.mo(id).target.is_some() {
                    self.a_face_target(id);
                    self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_SKESWG);
                }
            }
            Action::SkelFist => self.a_skel_fist(id),
            Action::VileChase => self.a_vile_chase(id),
            Action::VileStart => self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_VILATK),
            Action::StartFire => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_FLAMST);
                self.a_fire(id);
            }
            Action::FireCrackle => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_FLAME);
                self.a_fire(id);
            }
            Action::Fire => self.a_fire(id),
            Action::VileTarget => self.a_vile_target(id),
            Action::VileAttack => self.a_vile_attack(id),
            Action::FatRaise => {
                self.a_face_target(id);
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_MANATK);
            }
            Action::FatAttack1 => self.a_fat_attack(id, 1),
            Action::FatAttack2 => self.a_fat_attack(id, 2),
            Action::FatAttack3 => self.a_fat_attack(id, 3),
            Action::SkullAttack => self.a_skull_attack(id),
            Action::PainAttack => {
                if self.mo(id).target.is_some() {
                    self.a_face_target(id);
                    let a = self.mo(id).angle;
                    self.a_pain_shoot_skull(id, a);
                }
            }
            Action::PainDie => {
                self.mo_mut(id).flags &= !info::MF_SOLID; // A_Fall
                let a = self.mo(id).angle;
                self.a_pain_shoot_skull(id, a.wrapping_add(ANG90));
                self.a_pain_shoot_skull(id, a.wrapping_add(ANG180));
                self.a_pain_shoot_skull(id, a.wrapping_add(ANG270));
            }
            Action::KeenDie => self.a_keen_die(id),
            Action::Hoof => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_HOOF);
                self.a_chase(id);
            }
            Action::Metal => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_METAL);
                self.a_chase(id);
            }
            Action::BabyMetal => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_BSPWLK);
                self.a_chase(id);
            }
            Action::BrainAwake => self.a_brain_awake(),
            Action::BrainSpit => self.a_brain_spit(id),
            Action::SpawnSound => {
                self.start_sound(SoundOrigin::Mobj(id), sounds::SFX_BOSCUB);
                self.a_spawn_fly(id);
            }
            Action::SpawnFly => self.a_spawn_fly(id),
            other => self.missing(&format!("mobj action {other:?}")),
        }
    }

    // ------------------------------------------------------------ movement

    /// `P_CheckMeleeRange`.
    fn check_melee_range(&mut self, actor: usize) -> bool {
        let Some(pl) = self.mo(actor).target else { return false };
        let (a, p) = (self.mo(actor), self.mo(pl));
        let dist = aprox_distance(p.x.wrapping_sub(a.x), p.y.wrapping_sub(a.y));
        let r = self.mobjinfo[p.type_ as usize].radius;
        if dist >= (MELEERANGE - 20 * FRACUNIT).wrapping_add(r) {
            return false;
        }
        self.check_sight(actor, pl)
    }

    /// `P_CheckMissileRange`.
    fn check_missile_range(&mut self, actor: usize) -> bool {
        let t = self.mo(actor).target.expect("P_CheckMissileRange: no target");
        if !self.check_sight(actor, t) {
            return false;
        }
        if self.mo(actor).flags & info::MF_JUSTHIT != 0 {
            // the target just hit the enemy,
            // so fight back!
            self.mo_mut(actor).flags &= !info::MF_JUSTHIT;
            return true;
        }
        if self.mo(actor).reactiontime != 0 {
            return false; // do not attack yet
        }
        let (a, d) = (self.mo(actor), self.mo(t));
        // OPTIMIZE: get this from a global checksight
        let mut dist = aprox_distance(a.x.wrapping_sub(d.x), a.y.wrapping_sub(d.y)).wrapping_sub(64 * FRACUNIT);
        let ty = a.type_;
        if self.mobjinfo[ty as usize].meleestate == 0 {
            dist = dist.wrapping_sub(128 * FRACUNIT); // no melee attack, so fire more
        }
        dist >>= 16;
        if ty == info::MT_VILE && dist > 14 * 64 {
            return false; // too far away
        }
        if ty == info::MT_UNDEAD {
            if dist < 196 {
                return false; // close for fist attack
            }
            dist >>= 1;
        }
        if ty == info::MT_CYBORG || ty == info::MT_SPIDER || ty == info::MT_SKULL {
            dist >>= 1;
        }
        if dist > 200 {
            dist = 200;
        }
        if ty == info::MT_CYBORG && dist > 160 {
            dist = 160;
        }
        self.rnd.p_random() >= dist
    }

    /// `P_Move`: move in the current direction; false if the move is
    /// blocked.
    fn p_move(&mut self, actor: usize) -> bool {
        let movedir = self.mo(actor).movedir;
        if movedir == DI_NODIR {
            return false;
        }
        if movedir as u32 >= 8 {
            self.missing("Weird actor->movedir!");
            return false;
        }
        let (x, y, ty) = (self.mo(actor).x, self.mo(actor).y, self.mo(actor).type_);
        let speed = self.mobjinfo[ty as usize].speed;
        let tryx = x.wrapping_add(speed.wrapping_mul(XSPEED[movedir as usize]));
        let tryy = y.wrapping_add(speed.wrapping_mul(YSPEED[movedir as usize]));
        if !self.try_move(actor, tryx, tryy) {
            // open any specials
            if self.mo(actor).flags & info::MF_FLOAT != 0 && self.mv.floatok {
                // must adjust height
                let tmfloorz = self.mv.tmfloorz;
                let m = self.mo_mut(actor);
                if m.z < tmfloorz {
                    m.z = m.z.wrapping_add(FLOATSPEED);
                } else {
                    m.z = m.z.wrapping_sub(FLOATSPEED);
                }
                m.flags |= info::MF_INFLOAT;
                return true;
            }
            if self.mv.spechit.is_empty() {
                return false;
            }
            self.mo_mut(actor).movedir = DI_NODIR;
            let mut good = false;
            while let Some(ld) = self.mv.spechit.pop() {
                // if the special is not a door
                // that can be opened,
                // return false
                if self.use_special_line(actor, ld, 0) {
                    good = true;
                }
            }
            return good;
        }
        let m = self.mo_mut(actor);
        m.flags &= !info::MF_INFLOAT;
        if m.flags & info::MF_FLOAT == 0 {
            m.z = m.floorz;
        }
        true
    }

    /// `P_TryWalk`.
    fn try_walk(&mut self, actor: usize) -> bool {
        if !self.p_move(actor) {
            return false;
        }
        let r = self.rnd.p_random() & 15;
        self.mo_mut(actor).movecount = r;
        true
    }

    fn walk_dir(&mut self, actor: usize, dir: i32) -> bool {
        self.mo_mut(actor).movedir = dir;
        self.try_walk(actor)
    }

    /// `P_NewChaseDir`.
    fn new_chase_dir(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else {
            self.missing("P_NewChaseDir: called with no target");
            return;
        };
        let olddir = self.mo(actor).movedir;
        let turnaround = OPPOSITE[olddir.clamp(0, 8) as usize];
        let deltax = self.mo(t).x.wrapping_sub(self.mo(actor).x);
        let deltay = self.mo(t).y.wrapping_sub(self.mo(actor).y);
        let mut d = [0i32; 3];
        d[1] = if deltax > 10 * FRACUNIT {
            DI_EAST
        } else if deltax < -10 * FRACUNIT {
            4 // DI_WEST
        } else {
            DI_NODIR
        };
        d[2] = if deltay < -10 * FRACUNIT {
            6 // DI_SOUTH
        } else if deltay > 10 * FRACUNIT {
            2 // DI_NORTH
        } else {
            DI_NODIR
        };
        // try direct route
        if d[1] != DI_NODIR && d[2] != DI_NODIR {
            let dir = DIAGS[((usize::from(deltay < 0)) << 1) + usize::from(deltax > 0)];
            self.mo_mut(actor).movedir = dir;
            if dir != turnaround && self.try_walk(actor) {
                return;
            }
        }
        // try other directions
        if self.rnd.p_random() > 200 || deltay.wrapping_abs() > deltax.wrapping_abs() {
            d.swap(1, 2);
        }
        if d[1] == turnaround {
            d[1] = DI_NODIR;
        }
        if d[2] == turnaround {
            d[2] = DI_NODIR;
        }
        if d[1] != DI_NODIR && self.walk_dir(actor, d[1]) {
            // either moved forward or attacked
            return;
        }
        if d[2] != DI_NODIR && self.walk_dir(actor, d[2]) {
            return;
        }
        // there is no direct path to the player,
        // so pick another direction.
        if olddir != DI_NODIR && self.walk_dir(actor, olddir) {
            return;
        }
        // randomly determine direction of search
        if self.rnd.p_random() & 1 != 0 {
            for tdir in DI_EAST..=DI_SOUTHEAST {
                if tdir != turnaround && self.walk_dir(actor, tdir) {
                    return;
                }
            }
        } else {
            for tdir in (DI_EAST..=DI_SOUTHEAST).rev() {
                if tdir != turnaround && self.walk_dir(actor, tdir) {
                    return;
                }
            }
        }
        if turnaround != DI_NODIR && self.walk_dir(actor, turnaround) {
            return;
        }
        self.mo_mut(actor).movedir = DI_NODIR; // can not move
    }

    /// `A_Chase`: actor has a melee attack, so it tries to close as fast
    /// as possible.
    pub(crate) fn a_chase(&mut self, actor: usize) {
        {
            let m = self.mo_mut(actor);
            if m.reactiontime != 0 {
                m.reactiontime -= 1;
            }
        }
        // modify target threshold
        if self.mo(actor).threshold != 0 {
            let dead = match self.mo(actor).target {
                None => true,
                Some(t) => self.mo(t).health <= 0,
            };
            let m = self.mo_mut(actor);
            if dead {
                m.threshold = 0;
            } else {
                m.threshold -= 1;
            }
        }
        // turn towards movement direction if not there yet
        {
            let m = self.mo_mut(actor);
            if m.movedir < 8 {
                m.angle &= 7 << 29;
                let delta = m.angle.wrapping_sub((m.movedir as u32) << 29) as i32;
                if delta > 0 {
                    m.angle = m.angle.wrapping_sub(ANG90 / 2);
                } else if delta < 0 {
                    m.angle = m.angle.wrapping_add(ANG90 / 2);
                }
            }
        }
        let shootable = match self.mo(actor).target {
            None => false,
            Some(t) => self.mo(t).flags & info::MF_SHOOTABLE != 0,
        };
        if !shootable {
            // look for a new target
            if self.look_for_players(actor, true) {
                return; // got a new target
            }
            let s = self.mobjinfo[self.mo(actor).type_ as usize].spawnstate;
            self.set_mobj_state(actor, s);
            return;
        }
        // do not attack twice in a row
        if self.mo(actor).flags & info::MF_JUSTATTACKED != 0 {
            self.mo_mut(actor).flags &= !info::MF_JUSTATTACKED;
            if self.gameskill != SK_NIGHTMARE && !self.fastparm {
                self.new_chase_dir(actor);
            }
            return;
        }
        let inf = self.mobjinfo[self.mo(actor).type_ as usize];
        // check for melee attack
        if inf.meleestate != 0 && self.check_melee_range(actor) {
            if inf.attacksound != 0 {
                self.start_sound(SoundOrigin::Mobj(actor), inf.attacksound);
            }
            self.set_mobj_state(actor, inf.meleestate);
            return;
        }
        // check for missile attack
        if inf.missilestate != 0
            && !(self.gameskill < SK_NIGHTMARE && !self.fastparm && self.mo(actor).movecount != 0)
            && self.check_missile_range(actor)
        {
            self.set_mobj_state(actor, inf.missilestate);
            self.mo_mut(actor).flags |= info::MF_JUSTATTACKED;
            return;
        }
        // possibly choose another target
        if self.netgame && self.mo(actor).threshold == 0 {
            let t = self.mo(actor).target.expect("target checked above");
            if !self.check_sight(actor, t) && self.look_for_players(actor, true) {
                return; // got a new target
            }
        }
        // chase towards player
        {
            let m = self.mo_mut(actor);
            m.movecount -= 1;
        }
        if self.mo(actor).movecount < 0 || !self.p_move(actor) {
            self.new_chase_dir(actor);
        }
        // make active sound
        if inf.activesound != 0 && self.rnd.p_random() < 3 {
            self.start_sound(SoundOrigin::Mobj(actor), inf.activesound);
        }
    }

    // ------------------------------------------------------------ attacks

    /// `A_FaceTarget`.
    pub(crate) fn a_face_target(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        let (tx, ty, tflags) = (self.mo(t).x, self.mo(t).y, self.mo(t).flags);
        let m = self.mo_mut(actor);
        m.flags &= !info::MF_AMBUSH;
        m.angle = point_to_angle2(m.x, m.y, tx, ty);
        if tflags & info::MF_SHADOW != 0 {
            let r = self.rnd.p_random() - self.rnd.p_random();
            let m = self.mo_mut(actor);
            m.angle = m.angle.wrapping_add((r << 21) as u32);
        }
    }

    fn a_pos_attack(&mut self, actor: usize) {
        if self.mo(actor).target.is_none() {
            return;
        }
        self.a_face_target(actor);
        let mut angle = self.mo(actor).angle;
        let slope = self.aim_line_attack(actor, angle, MISSILERANGE);
        self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_PISTOL);
        let r = self.rnd.p_random() - self.rnd.p_random();
        angle = angle.wrapping_add((r << 20) as u32);
        let damage = ((self.rnd.p_random() % 5) + 1) * 3;
        self.line_attack(actor, angle, MISSILERANGE, slope, damage);
    }

    fn a_spos_attack(&mut self, actor: usize) {
        if self.mo(actor).target.is_none() {
            return;
        }
        self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_SHOTGN);
        self.a_face_target(actor);
        let bangle = self.mo(actor).angle;
        let slope = self.aim_line_attack(actor, bangle, MISSILERANGE);
        for _ in 0..3 {
            let r = self.rnd.p_random() - self.rnd.p_random();
            let angle = bangle.wrapping_add((r << 20) as u32);
            let damage = ((self.rnd.p_random() % 5) + 1) * 3;
            self.line_attack(actor, angle, MISSILERANGE, slope, damage);
        }
    }

    fn a_cpos_attack(&mut self, actor: usize) {
        if self.mo(actor).target.is_none() {
            return;
        }
        self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_SHOTGN);
        self.a_face_target(actor);
        let bangle = self.mo(actor).angle;
        let slope = self.aim_line_attack(actor, bangle, MISSILERANGE);
        let r = self.rnd.p_random() - self.rnd.p_random();
        let angle = bangle.wrapping_add((r << 20) as u32);
        let damage = ((self.rnd.p_random() % 5) + 1) * 3;
        self.line_attack(actor, angle, MISSILERANGE, slope, damage);
    }

    /// `A_CPosRefire` (chance 40) and `A_SpidRefire` (chance 10).
    fn a_monster_refire(&mut self, actor: usize, chance: i32) {
        // keep firing unless target got out of sight
        self.a_face_target(actor);
        if self.rnd.p_random() < chance {
            return;
        }
        let lost = match self.mo(actor).target {
            None => true,
            Some(t) => self.mo(t).health <= 0 || !self.check_sight(actor, t),
        };
        if lost {
            let s = self.mobjinfo[self.mo(actor).type_ as usize].seestate;
            self.set_mobj_state(actor, s);
        }
    }

    /// `A_BspiAttack` / `A_CyberAttack`.
    fn a_missile_attack(&mut self, actor: usize, ty: i32) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        // launch a missile
        let aim = self.aim_of(Some(t));
        self.spawn_missile_at(actor, aim, ty);
    }

    fn a_troop_attack(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        if self.check_melee_range(actor) {
            self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_CLAW);
            let damage = (self.rnd.p_random() % 8 + 1) * 3;
            self.damage_mobj(t, Some(actor), Some(actor), damage);
            return;
        }
        // launch a missile
        let aim = self.aim_of(Some(t));
        self.spawn_missile_at(actor, aim, info::MT_TROOPSHOT);
    }

    fn a_sarg_attack(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        if self.check_melee_range(actor) {
            let damage = ((self.rnd.p_random() % 10) + 1) * 4;
            self.damage_mobj(t, Some(actor), Some(actor), damage);
        }
    }

    fn a_head_attack(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        if self.check_melee_range(actor) {
            let damage = (self.rnd.p_random() % 6 + 1) * 10;
            self.damage_mobj(t, Some(actor), Some(actor), damage);
            return;
        }
        // launch a missile
        let aim = self.aim_of(Some(t));
        self.spawn_missile_at(actor, aim, info::MT_HEADSHOT);
    }

    fn a_bruis_attack(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        if self.check_melee_range(actor) {
            self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_CLAW);
            let damage = (self.rnd.p_random() % 8 + 1) * 10;
            self.damage_mobj(t, Some(actor), Some(actor), damage);
            return;
        }
        // launch a missile
        let aim = self.aim_of(Some(t));
        self.spawn_missile_at(actor, aim, info::MT_BRUISERSHOT);
    }

    fn a_skel_missile(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        self.mo_mut(actor).z += 16 * FRACUNIT; // so missile spawns higher
        let aim = self.aim_of(Some(t));
        let mo = self.spawn_missile_at(actor, aim, info::MT_TRACER);
        self.mo_mut(actor).z -= 16 * FRACUNIT; // back to normal
        let m = self.mo_mut(mo);
        m.x = m.x.wrapping_add(m.momx);
        m.y = m.y.wrapping_add(m.momy);
        m.tracer = Some(t);
    }

    fn a_tracer(&mut self, actor: usize) {
        if self.gametic & 3 != 0 {
            return;
        }
        // spawn a puff of smoke behind the rocket
        let (x, y, z, momx, momy) = {
            let m = self.mo(actor);
            (m.x, m.y, m.z, m.momx, m.momy)
        };
        self.spawn_puff(x, y, z);
        let th = self.spawn_mobj(x.wrapping_sub(momx), y.wrapping_sub(momy), z, info::MT_SMOKE);
        self.mo_mut(th).momz = FRACUNIT;
        let r = self.rnd.p_random() & 3;
        {
            let m = self.mo_mut(th);
            m.tics -= r;
            if m.tics < 1 {
                m.tics = 1;
            }
        }
        // adjust direction
        let Some(dest) = self.mo(actor).tracer else { return };
        if self.mo(dest).health <= 0 {
            return;
        }
        let (dx, dy, dz) = (self.mo(dest).x, self.mo(dest).y, self.mo(dest).z);
        // change angle
        let exact = point_to_angle2(x, y, dx, dy);
        let speed = self.mobjinfo[self.mo(actor).type_ as usize].speed;
        let m = self.mo_mut(actor);
        if exact != m.angle {
            if exact.wrapping_sub(m.angle) > 0x8000_0000 {
                m.angle = m.angle.wrapping_sub(TRACEANGLE);
                if exact.wrapping_sub(m.angle) < 0x8000_0000 {
                    m.angle = exact;
                }
            } else {
                m.angle = m.angle.wrapping_add(TRACEANGLE);
                if exact.wrapping_sub(m.angle) > 0x8000_0000 {
                    m.angle = exact;
                }
            }
        }
        let fa = (m.angle >> ANGLETOFINESHIFT) as usize;
        m.momx = fixed_mul(speed, finecosine(fa));
        m.momy = fixed_mul(speed, finesine(fa));
        // change slope
        let mut dist = aprox_distance(dx.wrapping_sub(m.x), dy.wrapping_sub(m.y));
        dist /= speed;
        if dist < 1 {
            dist = 1;
        }
        let slope = (dz.wrapping_add(40 * FRACUNIT).wrapping_sub(m.z)) / dist;
        if slope < m.momz {
            m.momz -= FRACUNIT / 8;
        } else {
            m.momz += FRACUNIT / 8;
        }
    }

    fn a_skel_fist(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        if self.check_melee_range(actor) {
            let damage = ((self.rnd.p_random() % 10) + 1) * 6;
            self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_SKEPCH);
            self.damage_mobj(t, Some(actor), Some(actor), damage);
        }
    }

    // ------------------------------------------------------------ arch-vile

    /// `PIT_VileCheck`: detect a corpse that could be raised.
    fn pit_vile_check(w: &mut World, thing: usize) -> bool {
        let m = w.mo(thing);
        if m.flags & info::MF_CORPSE == 0 {
            return true; // not a monster
        }
        if m.tics != -1 {
            return true; // not lying still yet
        }
        let inf = w.mobjinfo[m.type_ as usize];
        if inf.raisestate == info::S_NULL {
            return true; // monster doesn't have a raise state
        }
        let maxdist = inf.radius.wrapping_add(w.mobjinfo[info::MT_VILE as usize].radius);
        if m.x.wrapping_sub(w.viletryx).wrapping_abs() > maxdist
            || m.y.wrapping_sub(w.viletryy).wrapping_abs() > maxdist
        {
            return true; // not actually touching
        }
        w.corpsehit = Some(thing);
        let (x, y) = {
            let c = w.mo_mut(thing);
            c.momx = 0;
            c.momy = 0;
            c.height <<= 2;
            (c.x, c.y)
        };
        let check = w.check_position(thing, x, y);
        w.mo_mut(thing).height >>= 2;
        // doesn't fit here
        !check
    }

    fn a_vile_chase(&mut self, actor: usize) {
        let movedir = self.mo(actor).movedir;
        if movedir != DI_NODIR {
            // check for corpses to raise
            let (x, y, ty) = (self.mo(actor).x, self.mo(actor).y, self.mo(actor).type_);
            let speed = self.mobjinfo[ty as usize].speed;
            let md = (movedir as usize).min(7);
            self.viletryx = x.wrapping_add(speed.wrapping_mul(XSPEED[md]));
            self.viletryy = y.wrapping_add(speed.wrapping_mul(YSPEED[md]));
            let (ox, oy) = (self.level.bmaporgx, self.level.bmaporgy);
            let xl = (self.viletryx.wrapping_sub(ox).wrapping_sub(MAXRADIUS * 2)) >> MAPBLOCKSHIFT;
            let xh = (self.viletryx.wrapping_sub(ox).wrapping_add(MAXRADIUS * 2)) >> MAPBLOCKSHIFT;
            let yl = (self.viletryy.wrapping_sub(oy).wrapping_sub(MAXRADIUS * 2)) >> MAPBLOCKSHIFT;
            let yh = (self.viletryy.wrapping_sub(oy).wrapping_add(MAXRADIUS * 2)) >> MAPBLOCKSHIFT;
            for bx in xl..=xh {
                for by in yl..=yh {
                    // Call PIT_VileCheck to check
                    // whether object is a corpse
                    // that can be raised.
                    if !self.block_things_iterator(bx, by, World::pit_vile_check) {
                        let corpsehit = self.corpsehit.expect("PIT_VileCheck sets corpsehit");
                        // got one!
                        let temp = self.mo(actor).target;
                        self.mo_mut(actor).target = Some(corpsehit);
                        self.a_face_target(actor);
                        self.mo_mut(actor).target = temp;
                        self.set_mobj_state(actor, info::S_VILE_HEAL1);
                        self.start_sound(SoundOrigin::Mobj(corpsehit), sounds::SFX_SLOP);
                        let inf = self.mobjinfo[self.mo(corpsehit).type_ as usize];
                        self.set_mobj_state(corpsehit, inf.raisestate);
                        let c = self.mo_mut(corpsehit);
                        c.height <<= 2;
                        c.flags = inf.flags;
                        c.health = inf.spawnhealth;
                        c.target = None;
                        return;
                    }
                }
            }
        }
        // Return to normal attack.
        self.a_chase(actor);
    }

    /// `A_Fire`: keep fire in front of player unless out of sight.
    fn a_fire(&mut self, actor: usize) {
        let Some(dest) = self.mo(actor).tracer else { return };
        let Some(target) = self.mo(actor).target else {
            // P_SubstNullMobj's dummy has no subsector: the original
            // dereferences NULL in P_CheckSight.
            self.missing("A_Fire: no target");
            return;
        };
        // don't move it if the vile lost sight
        if !self.check_sight(target, dest) {
            return;
        }
        let (dx, dy, dz, dangle) = {
            let d = self.mo(dest);
            (d.x, d.y, d.z, d.angle)
        };
        let an = (dangle >> ANGLETOFINESHIFT) as usize;
        self.unset_thing_position(actor);
        {
            let m = self.mo_mut(actor);
            m.x = dx.wrapping_add(fixed_mul(24 * FRACUNIT, finecosine(an)));
            m.y = dy.wrapping_add(fixed_mul(24 * FRACUNIT, finesine(an)));
            m.z = dz;
        }
        self.set_thing_position(actor);
    }

    /// `A_VileTarget`: spawn the hellfire.
    fn a_vile_target(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        // (the original passes target->x twice)
        let (tx, tz) = (self.mo(t).x, self.mo(t).z);
        let fog = self.spawn_mobj(tx, tx, tz, info::MT_FIRE);
        self.mo_mut(actor).tracer = Some(fog);
        self.mo_mut(fog).target = Some(actor);
        self.mo_mut(fog).tracer = Some(t);
        self.a_fire(fog);
    }

    fn a_vile_attack(&mut self, actor: usize) {
        let Some(t) = self.mo(actor).target else { return };
        self.a_face_target(actor);
        if !self.check_sight(actor, t) {
            return;
        }
        self.start_sound(SoundOrigin::Mobj(actor), sounds::SFX_BAREXP);
        self.damage_mobj(t, Some(actor), Some(actor), 20);
        let mass = self.mobjinfo[self.mo(t).type_ as usize].mass;
        self.mo_mut(t).momz = 1000 * FRACUNIT / mass;
        let an = (self.mo(actor).angle >> ANGLETOFINESHIFT) as usize;
        let Some(fire) = self.mo(actor).tracer else { return };
        // move the fire between the vile and the player
        let (tx, ty) = (self.mo(t).x, self.mo(t).y);
        {
            let f = self.mo_mut(fire);
            f.x = tx.wrapping_sub(fixed_mul(24 * FRACUNIT, finecosine(an)));
            f.y = ty.wrapping_sub(fixed_mul(24 * FRACUNIT, finesine(an)));
        }
        self.radius_attack(fire, Some(actor), 70);
    }

    // ------------------------------------------------------------ mancubus

    fn set_missile_angle(&mut self, mo: usize, angle: u32) {
        let speed = self.mobjinfo[self.mo(mo).type_ as usize].speed;
        let m = self.mo_mut(mo);
        m.angle = angle;
        let an = (angle >> ANGLETOFINESHIFT) as usize;
        m.momx = fixed_mul(speed, finecosine(an));
        m.momy = fixed_mul(speed, finesine(an));
    }

    /// `A_FatAttack1`, `A_FatAttack2`, `A_FatAttack3`.
    fn a_fat_attack(&mut self, actor: usize, which: i32) {
        self.a_face_target(actor);
        let aim = self.aim_of(self.mo(actor).target);
        match which {
            1 => {
                // Change direction to ...
                let m = self.mo_mut(actor);
                m.angle = m.angle.wrapping_add(FATSPREAD);
                self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let mo = self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let a = self.mo(mo).angle.wrapping_add(FATSPREAD);
                self.set_missile_angle(mo, a);
            }
            2 => {
                // Now here choose opposite deviation.
                let m = self.mo_mut(actor);
                m.angle = m.angle.wrapping_sub(FATSPREAD);
                self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let mo = self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let a = self.mo(mo).angle.wrapping_sub(FATSPREAD * 2);
                self.set_missile_angle(mo, a);
            }
            _ => {
                let mo = self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let a = self.mo(mo).angle.wrapping_sub(FATSPREAD / 2);
                self.set_missile_angle(mo, a);
                let mo = self.spawn_missile_at(actor, aim, info::MT_FATSHOT);
                let a = self.mo(mo).angle.wrapping_add(FATSPREAD / 2);
                self.set_missile_angle(mo, a);
            }
        }
    }

    // ------------------------------------------------------------ lost soul, pain elemental

    /// `A_SkullAttack`: fly at the player like a missile.
    fn a_skull_attack(&mut self, actor: usize) {
        let Some(dest) = self.mo(actor).target else { return };
        self.mo_mut(actor).flags |= info::MF_SKULLFLY;
        let snd = self.mobjinfo[self.mo(actor).type_ as usize].attacksound;
        self.start_sound(SoundOrigin::Mobj(actor), snd);
        self.a_face_target(actor);
        let (dx, dy, dz, dh) = {
            let d = self.mo(dest);
            (d.x, d.y, d.z, d.height)
        };
        let m = self.mo_mut(actor);
        let an = (m.angle >> ANGLETOFINESHIFT) as usize;
        m.momx = fixed_mul(SKULLSPEED, finecosine(an));
        m.momy = fixed_mul(SKULLSPEED, finesine(an));
        let mut dist = aprox_distance(dx.wrapping_sub(m.x), dy.wrapping_sub(m.y));
        dist /= SKULLSPEED;
        if dist < 1 {
            dist = 1;
        }
        m.momz = (dz.wrapping_add(dh >> 1).wrapping_sub(m.z)) / dist;
    }

    /// `A_PainShootSkull`: spawn a lost soul and launch it at the target.
    fn a_pain_shoot_skull(&mut self, actor: usize, angle: u32) {
        // count total number of skull currently on the level
        let count = self.live_mobjs().filter(|(_, m)| m.type_ == info::MT_SKULL).count();
        // if there are allready 20 skulls on the level,
        // don't spit another one
        if count > 20 {
            return;
        }
        // okay, there's playe for another one
        let an = (angle >> ANGLETOFINESHIFT) as usize;
        let ty = self.mo(actor).type_;
        let prestep =
            4 * FRACUNIT + 3 * (self.mobjinfo[ty as usize].radius + self.mobjinfo[info::MT_SKULL as usize].radius) / 2;
        let (ax, ay, az) = (self.mo(actor).x, self.mo(actor).y, self.mo(actor).z);
        let x = ax.wrapping_add(fixed_mul(prestep, finecosine(an)));
        let y = ay.wrapping_add(fixed_mul(prestep, finesine(an)));
        let z = az.wrapping_add(8 * FRACUNIT);
        let newmobj = self.spawn_mobj(x, y, z, info::MT_SKULL);
        // Check for movements.
        let (nx, ny) = (self.mo(newmobj).x, self.mo(newmobj).y);
        if !self.try_move(newmobj, nx, ny) {
            // kill it immediately
            self.damage_mobj(newmobj, Some(actor), Some(actor), 10000);
            return;
        }
        self.mo_mut(newmobj).target = self.mo(actor).target;
        self.a_skull_attack(newmobj);
    }

    /// `A_KeenDie`: drop the Keen; open the tag 666 door when all are dead.
    fn a_keen_die(&mut self, mo: usize) {
        self.mo_mut(mo).flags &= !info::MF_SOLID; // A_Fall
        let ty = self.mo(mo).type_;
        // scan the remaining thinkers
        // to see if all Keens are dead
        if self.live_mobjs().any(|(id, m)| id != mo && m.type_ == ty && m.health > 0) {
            return; // other Keen not dead
        }
        self.ev_do_door(666, VLD_OPEN);
    }

    // ------------------------------------------------------------ boss brain

    fn a_brain_awake(&mut self) {
        // find all the target spots
        let targets: Vec<usize> =
            self.live_mobjs().filter(|(_, m)| m.type_ == info::MT_BOSSTARGET).map(|(id, _)| id).collect();
        self.braintargets = targets;
        self.braintargeton = 0;
        self.start_sound(SoundOrigin::None, sounds::SFX_BOSSIT);
    }

    fn a_brain_spit(&mut self, mo: usize) {
        self.brainspit_easy ^= 1;
        if self.gameskill <= SK_EASY && self.brainspit_easy == 0 {
            return;
        }
        if self.braintargets.is_empty() {
            self.missing("A_BrainSpit: no brain targets (division by zero)");
            return;
        }
        // shoot a cube at current target
        let targ = self.braintargets[self.braintargeton];
        self.braintargeton = (self.braintargeton + 1) % self.braintargets.len();
        // spawn brain missile
        let aim = self.aim_of(Some(targ));
        let newmobj = self.spawn_missile_at(mo, aim, info::MT_SPAWNSHOT);
        self.mo_mut(newmobj).target = Some(targ);
        let momy = self.mo(newmobj).momy;
        let tics = self.states[self.mo(newmobj).state as usize].tics;
        if momy == 0 || tics == 0 {
            self.missing("A_BrainSpit: division by zero");
            return;
        }
        let dy = self.mo(targ).y.wrapping_sub(self.mo(mo).y);
        self.mo_mut(newmobj).reactiontime = (dy / momy) / tics;
        self.start_sound(SoundOrigin::None, sounds::SFX_BOSPIT);
    }

    /// `A_SpawnFly`: travelling cube sound and spawning.
    fn a_spawn_fly(&mut self, mo: usize) {
        self.mo_mut(mo).reactiontime -= 1;
        if self.mo(mo).reactiontime != 0 {
            return; // still flying
        }
        let targ = self.aim_of(self.mo(mo).target);
        // First spawn teleport fog.
        let fog = self.spawn_mobj(targ.x, targ.y, targ.z, info::MT_SPAWNFIRE);
        self.start_sound(SoundOrigin::Mobj(fog), sounds::SFX_TELEPT);
        // Randomly select monster to spawn.
        let r = self.rnd.p_random();
        // Probability distribution (kind of :),
        // decreasing likelihood.
        let ty = if r < 50 {
            info::MT_TROOP
        } else if r < 90 {
            info::MT_SERGEANT
        } else if r < 120 {
            info::MT_SHADOWS
        } else if r < 130 {
            info::MT_PAIN
        } else if r < 160 {
            info::MT_HEAD
        } else if r < 162 {
            info::MT_VILE
        } else if r < 172 {
            info::MT_UNDEAD
        } else if r < 192 {
            info::MT_BABY
        } else if r < 222 {
            info::MT_FATSO
        } else if r < 246 {
            info::MT_KNIGHT
        } else {
            info::MT_BRUISER
        };
        let newmobj = self.spawn_mobj(targ.x, targ.y, targ.z, ty);
        if self.look_for_players(newmobj, true) {
            let s = self.mobjinfo[ty as usize].seestate;
            self.set_mobj_state(newmobj, s);
        }
        // telefrag anything in this spot
        let (nx, ny) = (self.mo(newmobj).x, self.mo(newmobj).y);
        self.teleport_move(newmobj, nx, ny);
        // remove self (i.e., cube).
        self.remove_mobj(mo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_tables() {
        // opposite[] pairs each direction with the one 180 degrees away.
        for d in 0..8 {
            assert_eq!(OPPOSITE[d], ((d + 4) % 8) as i32);
            assert_eq!(OPPOSITE[OPPOSITE[d] as usize], d as i32);
            // xspeed/yspeed point the opposite way too
            assert_eq!(XSPEED[d], -XSPEED[OPPOSITE[d] as usize]);
            assert_eq!(YSPEED[d], -YSPEED[OPPOSITE[d] as usize]);
        }
        assert_eq!(OPPOSITE[DI_NODIR as usize], DI_NODIR);
        // diags[((deltay<0)<<1)+(deltax>0)]: NW, NE, SW, SE
        assert_eq!(DIAGS, [3, 1, 5, 7]);
        assert_eq!((XSPEED[1] > 0, YSPEED[1] > 0), (true, true)); // NE
        assert_eq!((XSPEED[5] < 0, YSPEED[5] < 0), (true, true)); // SW
    }
}
