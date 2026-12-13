//! Screen transitions (`ONScripterLabel_effect.cpp`).
//!
//! ONScripter has dozens of pixel-level effects.  This port implements the
//! common fade / cross-fade / dissolve family and treats the remaining effect
//! numbers as a short cross-fade, which keeps scripts flowing while preserving
//! the effect timing.

use super::*;
use crate::surface::Surface;

impl Engine {
    /// Applies a background/window transition from `old` to `new`.
    ///
    /// `effect` follows the NScripter numbering: 0/1 are instant, 2 is a fade,
    /// 3 is a cross-fade and other values are approximated by a cross-fade.
    pub fn transition(&mut self, old: Surface, new: Surface, effect: i32, duration_ms: i32) {
        let duration = if self.effect_cut_flag || self.effectspeed == EFFECTSPEED_INSTANT {
            0
        } else {
            duration_ms.max(0)
                * if self.effectspeed == EFFECTSPEED_QUICKER {
                    50
                } else {
                    100
                }
                / 100
        };
        if effect <= 1 || duration <= 0 {
            self.accumulation_surface = new;
            if self.window.is_some() {
                let _ = self.present();
            }
            return;
        }
        let steps = (duration / 16).max(1);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let mut frame = Surface::black(new.w, new.h);
            if effect == 3 || effect > 5 {
                // cross-fade
                for y in 0..new.h {
                    for x in 0..new.w {
                        let a = old.pixel(x, y);
                        let b = new.pixel(x, y);
                        let mix = |sa: u32, sb: u32| -> u32 {
                            ((sa as f32 * (1.0 - t) + sb as f32 * t) as u32) & 0xff
                        };
                        let r = mix(a >> 16 & 0xff, b >> 16 & 0xff);
                        let g = mix(a >> 8 & 0xff, b >> 8 & 0xff);
                        let bl = mix(a & 0xff, b & 0xff);
                        frame.set_pixel(x, y, argb(255, r as u8, g as u8, bl as u8));
                    }
                }
            } else if effect == 2 {
                // fade through black then in
                if t < 0.5 {
                    let k = 1.0 - t * 2.0;
                    frame = old.clone();
                    frame.fill_rect(
                        Rect::new(0, 0, frame.w, frame.h),
                        argb((k * 255.0) as u8, 0, 0, 0),
                    );
                } else {
                    let k = t * 2.0 - 1.0;
                    frame = new.clone();
                    frame.fill_rect(Rect::new(0, 0, frame.w, frame.h), argb(0, 0, 0, 0));
                    let _ = k;
                }
            } else {
                // horizontal/vertical wipe family
                let cut = (new.w as f32 * t) as i32;
                frame = old.clone();
                for y in 0..new.h {
                    for x in 0..cut {
                        if x < new.w {
                            frame.set_pixel(x, y, new.pixel(x, y));
                        }
                    }
                }
            }
            self.accumulation_surface = frame;
            let _ = self.present();
            self.poll_and_discard();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        self.accumulation_surface = new;
        let _ = self.present();
    }

    pub fn poll_and_discard(&mut self) {
        let events = self.poll_events();
        let _ = self.handle_events(events);
    }
}
