//! Where the islands go: in three blocks, one at each end of the bar and one in the middle of the screen.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// Three blocks: at the left end, in the middle of the screen, and at the right end. `between` is the room two
/// neighbours of one block keep. The middle one gives way when it would come closer than `gap` to another.
pub fn blocks<K: Copy>(items: &[Vec<Item<K>>; 3], width: f32, gap: f32, margin: f32, between: impl Fn(K, K) -> f32) -> Vec<Placed<K>> {
    let long = |v: &[Item<K>]| v.iter().map(|i| i.w).sum::<f32>() + v.windows(2).map(|p| between(p[0].kind, p[1].kind)).sum::<f32>();
    let [left, middle, right] = [0, 1, 2].map(|i| long(&items[i]));
    let next_to = |w: f32| if w > 0.0 { margin + w + gap } else { margin };
    let (from, to) = (next_to(left), width - next_to(right) - middle);
    let starts = [margin, ((width - middle) / 2.0).round().min(to.floor()).max(from), (width - margin - right).round()];
    let mut out = vec![];
    for (v, mut x) in items.iter().zip(starts) {
        for (n, i) in v.iter().enumerate() {
            if n > 0 {
                x += between(v[n - 1].kind, i.kind);
            }
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w;
        }
    }
    out
}

/// Where something dragged along the bar goes: the block, and the place in it. `there` are the other things of each block,
/// with their left edge and width, or nothing for those that cannot be seen.
pub fn drop_place(there: &[Vec<Option<(f32, f32)>>; 3], width: f32, x: f32) -> (usize, usize) {
    let far = |b: &usize| {
        let seen = || there[*b].iter().flatten();
        // An empty block is where it would begin.
        let empty = [0.0, width / 2.0, width][*b];
        let from = seen().map(|i| i.0).reduce(f32::min).unwrap_or(empty);
        let to = seen().map(|i| i.0 + i.1).reduce(f32::max).unwrap_or(empty);
        (from - x).max(x - to).max(0.0)
    };
    let block = (0..3).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
    // Right behind the last one the pointer has passed.
    let at = there[block].iter().rposition(|i| i.is_some_and(|(l, w)| l + w / 2.0 < x)).map_or(0, |n| n + 1);
    (block, at)
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    /// Only the pill, `p`, keeps a distance.
    fn put(items: [&[Item<char>]; 3], width: f32) -> Vec<Placed<char>> {
        blocks(&items.map(|v| v.to_vec()), width, 8.0, 8.0, |a, b| if a == 'p' || b == 'p' { 8.0 } else { 0.0 })
    }
    #[test]
    fn the_middle_is_the_middle_of_the_screen_whatever_is_beside_it() {
        for left in [&[][..], &[it('t', 42.0)], &[it('t', 42.0), it('c', 150.0), it('p', 230.0)]] {
            let p = put([left, &[it('a', 346.0)], &[it('s', 232.0)]], 1920.0);
            let at = |k| p.iter().find(|x| x.kind == k).unwrap();
            assert_eq!((at('a').x, at('s').x + at('s').w), (787.0, 1912.0), "{p:?}");
            assert!(left.is_empty() || p[0].x == 8.0);
        }
    }
    #[test]
    fn a_block_is_one_piece_and_the_pill_stands_apart() {
        let p = put([&[it('t', 40.0), it('c', 100.0), it('p', 200.0), it('m', 90.0)], &[], &[]], 1920.0);
        assert_eq!(p.iter().map(|p| p.x).collect::<Vec<_>>(), [8.0, 48.0, 156.0, 364.0]);
    }
    #[test]
    fn what_is_dragged_goes_where_the_pointer_is() {
        // A long block on the right, and one on the left with something in it that cannot be seen.
        let there = [vec![None, Some((8.0, 200.0))], vec![Some((600.0, 200.0))], vec![Some((880.0, 135.0)), Some((1015.0, 150.0)), Some((1165.0, 363.0))]];
        let at = |x| drop_place(&there, 1536.0, x);
        assert_eq!((at(950.0), at(1100.0), at(1530.0)), ((2, 1), (2, 2), (2, 3)), "it stays in its block, wherever that reaches");
        assert_eq!((at(100.0), at(150.0), at(500.0)), ((0, 0), (0, 2), (1, 0)));
        // Alone in its block it does not leave it for a small step.
        let alone = [vec![None], vec![Some((800.0, 300.0))], vec![]];
        assert_eq!((drop_place(&alone, 1920.0, 1700.0), drop_place(&alone, 1920.0, 1200.0), drop_place(&alone, 1920.0, 60.0)), ((2, 0), (1, 1), (0, 0)));
    }
    #[test]
    fn blocks_never_lie_on_each_other() {
        // Too long on the right for the middle to stay there.
        let p = put([&[it('t', 40.0)], &[it('a', 300.0)], &[it('s', 500.0)]], 1000.0);
        assert_eq!(p.iter().map(|p| p.x).collect::<Vec<_>>(), [8.0, 184.0, 492.0]);
        let p = put([&[it('t', 400.0)], &[it('a', 300.0)], &[it('s', 200.0)]], 1000.0);
        assert_eq!(p[1].x, 416.0);
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
