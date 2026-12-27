// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::RefCell;
use std::collections::HashMap;

use iced::widget::image::Handle;
use iced::{Color, Point, Vector};

const SIDE: u32 = 64;
const STROKE: f32 = 6.0;
const INCOGNITO: &[u8; (SIDE * SIDE) as usize] = include_bytes!("../../assets/incognito-64.a8");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Glyph {
    Incognito,
    Unfold,
    Fold,
    Check,
}

thread_local! {
    static TINTED: RefCell<HashMap<(Glyph, [u8; 4]), Handle>> = RefCell::default();
}

pub(crate) fn glyph(glyph: Glyph, color: Color) -> Handle {
    let key = (glyph, color.into_rgba8());
    TINTED.with(|tinted| {
        tinted
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| tint(&glyph.mask(), key.1))
            .clone()
    })
}

impl Glyph {
    fn mask(self) -> Vec<u8> {
        match self {
            Self::Incognito => INCOGNITO.to_vec(),
            Self::Unfold => stroke([(12.0, 22.0), (32.0, 42.0), (52.0, 22.0)]),
            Self::Fold => stroke([(12.0, 42.0), (32.0, 22.0), (52.0, 42.0)]),
            Self::Check => stroke([(10.0, 34.0), (26.0, 50.0), (54.0, 16.0)]),
        }
    }
}

fn stroke(corners: [(f32, f32); 3]) -> Vec<u8> {
    let [start, turn, end] = corners.map(Point::from);
    (0..SIDE * SIDE)
        .map(|index| {
            let pixel = Point::new((index % SIDE) as f32 + 0.5, (index / SIDE) as f32 + 0.5);
            let distance = distance(pixel, start, turn).min(distance(pixel, turn, end));
            ((STROKE / 2.0 + 0.5 - distance).clamp(0.0, 1.0) * 255.0) as u8
        })
        .collect()
}

fn distance(pixel: Point, start: Point, end: Point) -> f32 {
    let dot = |a: Vector, b: Vector| a.x * b.x + a.y * b.y;
    let (line, offset) = (end - start, pixel - start);
    let along = (dot(offset, line) / dot(line, line)).clamp(0.0, 1.0);
    pixel.distance(start + line * along)
}

fn tint(mask: &[u8], [r, g, b, _]: [u8; 4]) -> Handle {
    let pixels = mask.iter().flat_map(|&a| [r, g, b, a]).collect::<Vec<u8>>();
    Handle::from_rgba(SIDE, SIDE, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(glyph: Glyph, x: u32, y: u32) -> bool {
        glyph.mask()[(y * SIDE + x) as usize] == u8::MAX
    }

    #[test]
    fn arrows_point_where_the_list_goes() {
        assert!(covered(Glyph::Unfold, 32, 41) && !covered(Glyph::Unfold, 32, 22));
        assert!(covered(Glyph::Fold, 32, 22) && !covered(Glyph::Fold, 32, 41));
        assert!(covered(Glyph::Check, 26, 49) && !covered(Glyph::Check, 10, 16));
    }
}
