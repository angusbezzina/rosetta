//! Packing: parts onto lots inside a district, and districts into strips.

use crate::{Footprint, Rect, VACANCY};

/// The narrowest district, in lots.
pub const MIN_DISTRICT_W: i32 = 4;

/// Lot occupancy for one district: a fixed width and as many rows as needed.
#[derive(Debug, Clone)]
pub struct Grid {
    pub w: i32,
    cells: Vec<bool>,
    /// One past the last row with an occupied lot.
    used_rows: i32,
    /// No lot before this index is free.
    first_free: usize,
}

impl Grid {
    pub fn new(w: i32) -> Grid {
        Grid {
            w: w.max(1),
            cells: Vec::new(),
            used_rows: 0,
            first_free: 0,
        }
    }

    pub fn used_rows(&self) -> i32 {
        self.used_rows
    }

    fn cell(&self, x: i32, y: i32) -> bool {
        let i = (y * self.w + x) as usize;
        self.cells.get(i).copied().unwrap_or(false)
    }

    /// Whether a footprint fits with its north-west corner at `(x, y)`.
    pub fn free(&self, x: i32, y: i32, fp: Footprint) -> bool {
        if x < 0 || y < 0 || x + fp.w > self.w {
            return false;
        }
        (y..y + fp.h).all(|yy| (x..x + fp.w).all(|xx| !self.cell(xx, yy)))
    }

    pub fn occupy(&mut self, x: i32, y: i32, fp: Footprint) {
        let need = ((y + fp.h) * self.w) as usize;
        if self.cells.len() < need {
            self.cells.resize(need, false);
        }
        for yy in y..y + fp.h {
            for xx in x..x + fp.w {
                self.cells[(yy * self.w + xx) as usize] = true;
            }
        }
        self.used_rows = self.used_rows.max(y + fp.h);
        while self.cells.get(self.first_free).copied().unwrap_or(false) {
            self.first_free += 1;
        }
    }

    /// The first position at or after lot index `from`, in reading order,
    /// where the footprint fits, staying within `max_rows` when given.
    pub fn first_fit(
        &self,
        from: usize,
        fp: Footprint,
        max_rows: Option<i32>,
    ) -> Option<(i32, i32)> {
        if fp.w > self.w {
            return None;
        }
        let w = self.w as usize;
        let mut i = from.max(self.first_free);
        loop {
            let x = (i % w) as i32;
            let y = (i / w) as i32;
            if max_rows.is_some_and(|m| y + fp.h > m) {
                return None;
            }
            if x + fp.w > self.w {
                i = (i / w + 1) * w;
                continue;
            }
            if self.free(x, y, fp) {
                return Some((x, y));
            }
            i += 1;
        }
    }
}

/// One thing to pack: its footprint and, maybe, a pinned lot.
#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub fp: Footprint,
    pub pin: Option<(i32, i32)>,
}

/// A packed district: its size and each item's lot, relative to its
/// north-west corner, in input order.
#[derive(Debug, Clone, PartialEq)]
pub struct Packed {
    pub w: i32,
    pub h: i32,
    pub at: Vec<(i32, i32)>,
    /// Whether each item sits on its pin.
    pub pinned: Vec<bool>,
    /// Lots covered.
    pub used: i64,
}

/// The width a district gets on its own: square-ish, with room to spare.
pub fn natural_width(items: &[Item]) -> i32 {
    let area: i64 = items.iter().map(|i| i.fp.area()).sum();
    let side = ((area as f64) / (1.0 - VACANCY)).sqrt().ceil() as i32;
    items
        .iter()
        .map(|i| i.fp.w + i.pin.map_or(0, |(x, _)| x.max(0)))
        .fold(side.max(MIN_DISTRICT_W), i32::max)
}

/// Pack items in order: pinned items first on their pins, then the rest by
/// first fit in reading order. With `max_rows`, give up (`None`) when
/// something does not fit. The result keeps at least [`VACANCY`] free.
pub fn pack(items: &[Item], w: i32, max_rows: Option<i32>) -> Option<Packed> {
    let mut grid = Grid::new(w);
    let mut at = vec![(0, 0); items.len()];
    let mut pinned = vec![false; items.len()];
    for (i, it) in items.iter().enumerate() {
        // A bounded pack cannot honour a pin past its edge: the district
        // has to grow, which only an unbounded pack can do.
        if let (Some((x, y)), Some(m)) = (it.pin, max_rows)
            && (x + it.fp.w > w || y + it.fp.h > m)
        {
            return None;
        }
        if let Some((x, y)) = it.pin
            && grid.free(x, y, it.fp)
        {
            grid.occupy(x, y, it.fp);
            at[i] = (x, y);
            pinned[i] = true;
        }
    }
    let mut cursor = 0usize;
    for (i, it) in items.iter().enumerate() {
        if pinned[i] {
            continue;
        }
        let (x, y) = grid.first_fit(cursor, it.fp, max_rows)?;
        grid.occupy(x, y, it.fp);
        at[i] = (x, y);
        cursor = (y * grid.w + x + it.fp.w) as usize;
    }
    let used: i64 = items.iter().map(|i| i.fp.area()).sum();
    // A bounded pack keeps the district's size: it only has to fit.
    let h = match max_rows {
        Some(m) => m,
        None => {
            let mut h = grid.used_rows().max(1);
            let total = |h: i32| i64::from(w) * i64::from(h);
            while ((total(h) - used) as f64) < VACANCY * total(h) as f64 {
                h += 1;
            }
            h
        }
    };
    Some(Packed {
        w,
        h,
        at,
        pinned,
        used,
    })
}

/// A plane width that makes the strips roughly square.
pub fn strip_width(sizes: &[(i32, i32)], gap: i32) -> i32 {
    let area: i64 = sizes
        .iter()
        .map(|(w, h)| i64::from(w + gap) * i64::from(h + gap))
        .sum();
    let side = (area as f64).sqrt().ceil() as i32;
    sizes.iter().map(|(w, _)| *w).fold(side.max(1), i32::max)
}

/// Lay rectangles out left to right in order, starting a new strip when the
/// next would pass `width`. Every rectangle in a strip takes the strip's
/// height, so strips read as rows of blocks. Rects start at `(0, y0)`.
pub fn strips(sizes: &[(i32, i32)], width: i32, gap: i32, y0: i32) -> Vec<Rect> {
    let mut out = Vec::with_capacity(sizes.len());
    let mut x = 0;
    let mut y = y0;
    let mut start = 0;
    let mut strip_h = 0;
    let close = |out: &mut Vec<Rect>, start: usize, h: i32| {
        for r in &mut out[start..] {
            r.h = h;
        }
    };
    for &(w, h) in sizes {
        if x > 0 && x + w > width {
            close(&mut out, start, strip_h);
            y += strip_h + gap;
            x = 0;
            start = out.len();
            strip_h = 0;
        }
        out.push(Rect::new(x, y, w, h));
        x += w + gap;
        strip_h = strip_h.max(h);
    }
    close(&mut out, start, strip_h);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(w: i32, h: i32) -> Item {
        Item {
            fp: Footprint { w, h },
            pin: None,
        }
    }

    #[test]
    fn packs_in_reading_order_with_room_to_spare() {
        let items: Vec<Item> = (0..6).map(|_| item(2, 2)).collect();
        let w = natural_width(&items);
        let p = pack(&items, w, None).unwrap();
        assert_eq!(p.at[0], (0, 0));
        assert_eq!(p.at[1], (2, 0));
        let total = i64::from(p.w) * i64::from(p.h);
        assert!((total - p.used) as f64 >= VACANCY * total as f64);
    }

    #[test]
    fn pins_win_and_others_flow_around_them() {
        let mut items: Vec<Item> = (0..3).map(|_| item(2, 2)).collect();
        items[2].pin = Some((0, 0));
        let p = pack(&items, 4, None).unwrap();
        assert_eq!(p.at[2], (0, 0));
        assert!(p.pinned[2]);
        assert_eq!(p.at[0], (2, 0));
        assert_eq!(p.at[1], (0, 2));
    }

    #[test]
    fn bounded_pack_gives_up_when_full() {
        let items: Vec<Item> = (0..5).map(|_| item(2, 2)).collect();
        assert!(pack(&items, 4, Some(4)).is_none());
        assert!(pack(&items[..3], 4, Some(4)).is_some());
    }

    #[test]
    fn strips_share_heights() {
        let r = strips(&[(3, 2), (3, 4), (3, 1)], 7, 1, 0);
        assert_eq!(r[0], Rect::new(0, 0, 3, 4));
        assert_eq!(r[1], Rect::new(4, 0, 3, 4));
        assert_eq!(r[2], Rect::new(0, 5, 3, 1));
    }
}
