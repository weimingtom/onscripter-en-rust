//! Window creation, presentation and input polling via minifb.
//!
//! This replaces SDL 1.2's video/event subsystem.  The software surface is
//! scaled to the current window size with bilinear filtering, so resizing the
//! window keeps the game playable.

use crate::input::{map_minifb_key, Event, MouseButton};
use crate::surface::Surface;
use minifb::{MouseButton as MButton, MouseMode, Window as MiniWindow, WindowOptions};
use std::collections::HashSet;

pub struct Window {
    inner: MiniWindow,
    keys: HashSet<i32>,
    mouse: [bool; 3],
    mouse_pos: (i32, i32),
    scaled: Vec<u32>,
    title: String,
}

impl Window {
    pub fn new(title: &str, width: i32, height: i32) -> Result<Window, String> {
        let mut inner = MiniWindow::new(
            title,
            width.max(1) as usize,
            height.max(1) as usize,
            WindowOptions {
                resize: true,
                scale: minifb::Scale::X1,
                ..WindowOptions::default()
            },
        )
        .map_err(|e| format!("couldn't create window: {e}"))?;
        inner.set_target_fps(60);
        Ok(Window {
            inner,
            keys: HashSet::new(),
            mouse: [false; 3],
            mouse_pos: (0, 0),
            scaled: Vec::new(),
            title: title.to_string(),
        })
    }

    pub fn is_open(&self) -> bool {
        self.inner.is_open()
    }

    pub fn size(&self) -> (i32, i32) {
        let (w, h) = self.inner.get_size();
        (w as i32, h as i32)
    }

    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_string();
        self.inner.set_title(title);
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Maps window coordinates to game-surface coordinates.
    pub fn to_screen(&self, game_w: i32, game_h: i32) -> (i32, i32) {
        let (ww, wh) = self.size();
        if ww <= 0 || wh <= 0 {
            return (0, 0);
        }
        (
            self.mouse_pos.0 * game_w / ww,
            self.mouse_pos.1 * game_h / wh,
        )
    }

    /// Polls input and returns the events that occurred since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if !self.inner.is_open() {
            events.push(Event::Quit);
            return events;
        }

        let shift = self.inner.is_key_down(minifb::Key::LeftShift)
            || self.inner.is_key_down(minifb::Key::RightShift);

        let mut now = HashSet::new();
        for k in self.inner.get_keys() {
            if let Some(code) = map_minifb_key(k) {
                now.insert(code);
            }
        }
        for &code in now.difference(&self.keys) {
            let unicode = crate::input::key_to_char(code, shift)
                .map(|c| c as u32)
                .unwrap_or(0);
            events.push(Event::KeyDown { key: code, unicode });
        }
        for &code in self.keys.difference(&now) {
            events.push(Event::KeyUp { key: code });
        }
        self.keys = now;

        let pos = self
            .inner
            .get_mouse_pos(MouseMode::Discard)
            .map(|(x, y)| (x as i32, y as i32))
            .unwrap_or(self.mouse_pos);
        if pos != self.mouse_pos {
            self.mouse_pos = pos;
            events.push(Event::MouseMotion { x: pos.0, y: pos.1 });
        }

        for (idx, mb) in [MButton::Left, MButton::Middle, MButton::Right]
            .into_iter()
            .enumerate()
        {
            let down = self.inner.get_mouse_down(mb);
            if down != self.mouse[idx] {
                self.mouse[idx] = down;
                let button = match idx {
                    0 => MouseButton::Left,
                    1 => MouseButton::Middle,
                    _ => MouseButton::Right,
                };
                if down {
                    events.push(Event::MouseButtonDown {
                        x: pos.0,
                        y: pos.1,
                        button,
                    });
                } else {
                    events.push(Event::MouseButtonUp {
                        x: pos.0,
                        y: pos.1,
                        button,
                    });
                }
            }
        }

        if let Some((_, wy)) = self.inner.get_scroll_wheel() {
            if wy.abs() > 0.01 {
                events.push(Event::MouseWheel { up: wy > 0.0 });
            }
        }

        events
    }

    /// Scales and presents a software surface.
    pub fn present(&mut self, screen: &Surface) -> Result<(), String> {
        let (ww, wh) = self.inner.get_size();
        if ww == 0 || wh == 0 {
            return Ok(());
        }
        let ww = ww as i32;
        let wh = wh as i32;
        let buffer: &[u32] = if ww == screen.w && wh == screen.h {
            &screen.pixels
        } else {
            let scaled = screen.resize_bilinear(ww, wh);
            self.scaled = scaled.pixels;
            &self.scaled
        };
        self.inner
            .update_with_buffer(buffer, ww as usize, wh as usize)
            .map_err(|e| format!("failed to present frame: {e}"))
    }

    pub fn set_fullscreen(&mut self, _fullscreen: bool) {
        // minifb has no portable fullscreen switch; the window can be resized
        // by the user and the game scales to fill it.
    }

    pub fn minimize(&mut self) {
        // No portable minimize operation in minifb.
    }

    pub fn set_cursor_visible(&mut self, _visible: bool) {}
}
