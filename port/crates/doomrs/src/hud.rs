//! The heads-up display: hu_stuff.c and hu_lib.c in single player, the
//! message line at the top of the screen. (The chat line is never on, and
//! the level title is only drawn with the automap.)

use crate::stbar::Patch;
use crate::video::SCREENWIDTH;
use crate::wad::{Wad, WadError};
use crate::world::World;

const HU_FONTSTART: u8 = b'!';
const HU_FONTEND: u8 = b'_';
const HU_MAXLINELENGTH: usize = 80;
const HU_MSGTIMEOUT: i32 = 4 * 35;

/// `hu_textline_t`.
#[derive(Clone, Debug, Default)]
struct TextLine {
    x: i32,
    y: i32,
    l: Vec<u8>,
    needsupdate: i32,
}

impl TextLine {
    /// `HUlib_clearTextLine`.
    fn clear(&mut self) {
        self.l.clear();
        self.needsupdate = 1;
    }

    /// `HUlib_addCharToTextLine`.
    fn add_char(&mut self, ch: u8) -> bool {
        if self.l.len() == HU_MAXLINELENGTH {
            false
        } else {
            self.l.push(ch);
            self.needsupdate = 4;
            true
        }
    }

    /// `HUlib_drawTextLine` without the cursor.
    fn draw(&self, screen: &mut [u8], font: &[Patch]) -> Result<(), WadError> {
        let mut x = self.x;
        for &ch in &self.l {
            let c = ch.to_ascii_uppercase();
            if c != b' ' && (HU_FONTSTART..=b'_').contains(&c) {
                let f = &font[(c - HU_FONTSTART) as usize];
                let w = f.width();
                if x + w > SCREENWIDTH as i32 {
                    break;
                }
                f.draw(screen, x, self.y)?;
                x += w;
            } else {
                x += 4;
                if x >= SCREENWIDTH as i32 {
                    break;
                }
            }
        }
        Ok(())
    }

    /// `HUlib_eraseTextLine` with the view filling the screen's width
    /// (`viewwindowx` 0): only the update count goes down.
    fn erase(&mut self) {
        if self.needsupdate != 0 {
            self.needsupdate -= 1;
        }
    }
}

/// The HUD's state.
#[derive(Clone, Debug)]
pub struct Hud {
    font: Vec<Patch>,
    /// `w_message` (one line).
    message: TextLine,
    message_laston: bool,
    message_on: bool,
    message_dontfuckwithme: bool,
    message_nottobefuckedwith: bool,
    message_counter: i32,
    headsupactive: bool,
    /// `showMessages` (the default config: on).
    pub show_messages: bool,
}

impl Hud {
    /// `HU_Init`.
    pub fn init(wad: &mut Wad) -> Result<Hud, WadError> {
        let mut font = Vec::new();
        for j in HU_FONTSTART..=HU_FONTEND {
            font.push(Patch::load(wad, format!("STCFN{j:03}").as_bytes())?);
        }
        Ok(Hud {
            font,
            message: TextLine::default(),
            message_laston: true,
            message_on: false,
            message_dontfuckwithme: false,
            message_nottobefuckedwith: false,
            message_counter: 0,
            headsupactive: false,
            show_messages: true,
        })
    }

    /// `HU_Start`.
    pub fn start(&mut self) {
        self.message_on = false;
        self.message_dontfuckwithme = false;
        self.message_nottobefuckedwith = false;
        // HUlib_initSText(&w_message, HU_MSGX, HU_MSGY, 1, ...)
        self.message_laston = true;
        self.message = TextLine { x: 0, y: 0, l: Vec::new(), needsupdate: 1 };
        self.headsupactive = true;
    }

    /// `HU_Ticker`: takes the console player's message.
    pub fn ticker(&mut self, w: &mut World) {
        // tick down message counter if message is up
        if self.message_counter != 0 {
            self.message_counter -= 1;
            if self.message_counter == 0 {
                self.message_on = false;
                self.message_nottobefuckedwith = false;
            }
        }
        if self.show_messages || self.message_dontfuckwithme {
            let cp = w.consoleplayer;
            // display message if necessary
            if w.players[cp].message.is_some() && (!self.message_nottobefuckedwith || self.message_dontfuckwithme) {
                let msg = w.players[cp].message.take().unwrap_or_default();
                // HUlib_addMessageToSText: HUlib_addLineToSText, then the
                // characters.
                self.message.clear();
                self.message.needsupdate = 4;
                for &c in msg.as_bytes() {
                    self.message.add_char(c);
                }
                self.message_on = true;
                self.message_counter = HU_MSGTIMEOUT;
                self.message_nottobefuckedwith = self.message_dontfuckwithme;
                self.message_dontfuckwithme = false;
            }
        }
        if w.netgame {
            w.missing("HU_Ticker: chat in a net game");
        }
    }

    /// `HU_Erase` (the view is as wide as the screen).
    pub fn erase(&mut self) {
        if self.message_laston && !self.message_on {
            self.message.needsupdate = 4;
        }
        self.message.erase();
        self.message_laston = self.message_on;
    }

    /// `HU_Drawer` without the automap.
    pub fn drawer(&self, screen: &mut [u8]) -> Result<(), WadError> {
        if self.message_on {
            self.message.draw(screen, &self.font)?;
        }
        Ok(())
    }
}
