//! What `D_Display` draws: the screen buffer (`I_VideoBuffer`), the palette
//! `I_SetPalette` last set, the 3D view, the status bar, the heads-up
//! messages, title pages and the pixels of f_wipe.c's melt.

use crate::game::Game;
use crate::hud::Hud;
use crate::render::{init_pic_anims, update_anims, Anim, Renderer};
use crate::stbar::{Patch, StatusBar};
use crate::tables::GAMMATABLE;
use crate::video::{SCREENHEIGHT, SCREENWIDTH};
use crate::wad::WadError;

/// The drawing side of the game.
pub struct Video {
    pub r: Renderer,
    anims: Vec<Anim>,
    pub st: StatusBar,
    pub hu: Hud,
    /// The colours `I_SetPalette` last set (gamma 0), by palette index.
    pub pal: [[u8; 3]; 256],
    /// `usegamma` (the default config: 0).
    pub usegamma: usize,
    /// Statics of `D_Display`.
    pub(crate) oldgamestate: i32,
    pub(crate) fullscreen: bool,
}

impl Video {
    /// `R_Init`'s view setup (`screenblocks` 10, high detail), `P_InitPicAnims`,
    /// `HU_Init` and `ST_Init`.
    pub fn new(g: &mut Game) -> Result<Video, WadError> {
        let anims = init_pic_anims(&g.rd, &g.wad)?;
        let mut r = Renderer::new(&g.rd);
        r.set_view_size(10, 0);
        let hu = Hud::init(&mut g.wad)?;
        let st = StatusBar::init(&mut g.wad)?;
        Ok(Video {
            r,
            anims,
            st,
            hu,
            pal: [[0; 3]; 256],
            usegamma: 0,
            oldgamestate: -1,
            fullscreen: false,
        })
    }

    /// `I_SetPalette` with PLAYPAL palette `n`.
    pub fn set_palette(&mut self, n: i32) {
        let gt = &GAMMATABLE[self.usegamma];
        let src = self.st.playpal(n);
        for i in 0..256 {
            for c in 0..3 {
                self.pal[i][c] = gt[src[i * 3 + c] as usize];
            }
        }
    }

    /// `D_PageDrawer`.
    pub fn draw_page(&mut self, g: &mut Game, pagename: &[u8]) -> Result<(), WadError> {
        let p = Patch::load(&mut g.wad, pagename)?;
        p.draw(&mut self.r.screen, 0, 0)
    }

    /// `R_RenderPlayerView` for the console player, with the texture and
    /// flat animations `P_UpdateSpecials` last set.
    pub fn render_view(&mut self, g: &mut Game) -> Result<(), WadError> {
        update_anims(&self.anims, &mut g.rd, g.world.leveltime - 1);
        let cp = g.world.consoleplayer;
        self.r.render_player_view(&mut g.world, &mut g.rd, &mut g.wad, g.skytexture, g.skyflatnum, cp)
    }
}

/// The melt of f_wipe.c (`wipe_ScreenWipe` with `wipe_Melt`) on the screen.
#[derive(Default)]
pub(crate) struct Melt {
    go: bool,
    y: Vec<i32>,
    /// `wipe_scr_start` and `wipe_scr_end` as shorts, column-major after
    /// `wipe_initMelt` (empty without pixels).
    start: Vec<u16>,
    end: Vec<u16>,
}

fn shorts(b: &[u8]) -> Vec<u16> {
    b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
}

/// `wipe_shittyColMajorXform`.
fn col_major(a: &[u16], width: usize, height: usize) -> Vec<u16> {
    let mut d = vec![0u16; width * height];
    for y in 0..height {
        for x in 0..width {
            d[x * height + y] = a[y * width + x];
        }
    }
    d
}

impl Melt {
    /// `wipe_StartScreen` and `wipe_EndScreen`'s copies of the screen.
    pub(crate) fn with_screens(start: &[u8], end: &[u8]) -> Melt {
        Melt { go: false, y: Vec::new(), start: shorts(start), end: shorts(end) }
    }

    /// One `wipe_ScreenWipe(wipe_Melt, ...)` call; `screen` is
    /// `I_VideoBuffer` (`None`: count the frames only).
    pub(crate) fn screen_wipe(
        &mut self,
        rnd: &mut crate::random::Random,
        mut screen: Option<&mut [u8]>,
        width: i32,
        height: i32,
        ticks: i32,
    ) -> bool {
        let pixels = screen.is_some() && !self.start.is_empty();
        // initial stuff
        if !self.go {
            self.go = true;
            // wipe_initMelt
            if pixels {
                if let Some(s) = screen.as_deref_mut() {
                    // memcpy(wipe_scr, wipe_scr_start, width*height)
                    for (i, v) in self.start.iter().enumerate() {
                        let b = v.to_le_bytes();
                        s[2 * i] = b[0];
                        s[2 * i + 1] = b[1];
                    }
                }
                let hw = width as usize / 2;
                self.start = col_major(&self.start, hw, height as usize);
                self.end = col_major(&self.end, hw, height as usize);
            }
            // setup initial column positions
            // (y<0 => not ready to scroll yet)
            let w = width as usize;
            self.y = vec![0; w];
            self.y[0] = -(rnd.m_random() % 16);
            for i in 1..w {
                let r = (rnd.m_random() % 3) - 1;
                self.y[i] = self.y[i - 1] + r;
                if self.y[i] > 0 {
                    self.y[i] = 0;
                } else if self.y[i] == -16 {
                    self.y[i] = -15;
                }
            }
        }
        // wipe_doMelt on width/2 columns (the screen as shorts)
        let mut done = true;
        let mut ticks = ticks;
        let hw = width as usize / 2;
        let h = height as usize;
        while ticks > 0 {
            ticks -= 1;
            for i in 0..hw {
                let yi = self.y[i];
                if yi < 0 {
                    self.y[i] += 1;
                    done = false;
                } else if yi < height {
                    let mut dy = if yi < 16 { yi + 1 } else { 8 };
                    if yi + dy >= height {
                        dy = height - yi;
                    }
                    if pixels {
                        if let Some(s) = screen.as_deref_mut() {
                            let mut put = |row: usize, v: u16| {
                                let at = 2 * (row * hw + i);
                                let b = v.to_le_bytes();
                                s[at] = b[0];
                                s[at + 1] = b[1];
                            };
                            let y0 = yi as usize;
                            for j in 0..dy as usize {
                                put(y0 + j, self.end[i * h + y0 + j]);
                            }
                            let y1 = (yi + dy) as usize;
                            for j in 0..h - y1 {
                                put(y1 + j, self.start[i * h + j]);
                            }
                        }
                    }
                    self.y[i] += dy;
                    done = false;
                }
            }
        }
        if done {
            self.go = false;
        }
        done
    }
}

/// Screen size check for the wipe buffers.
pub const SCREEN_BYTES: usize = SCREENWIDTH * SCREENHEIGHT;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    /// The melt starts from the start screen and ends on the end screen.
    #[test]
    fn melt_ends_on_end_screen() {
        let start: Vec<u8> = (0..SCREEN_BYTES).map(|i| (i % 251) as u8).collect();
        let end: Vec<u8> = (0..SCREEN_BYTES).map(|i| (i % 13) as u8 + 100).collect();
        let mut screen = end.clone();
        let mut melt = Melt::with_screens(&start, &end);
        screen.copy_from_slice(&start);
        let mut rnd = Random::new();
        let mut frames = 0;
        while !melt.screen_wipe(&mut rnd, Some(&mut screen), 320, 200, 1) {
            frames += 1;
            assert!(frames < 1000);
        }
        assert!(frames > 10);
        assert_eq!(screen, end);
    }
}
