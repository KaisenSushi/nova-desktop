//! Which apps are open and where, to open them again: after the next sign-in, or as a workspace somebody has saved.
//! Only the app and its place are kept. No titles, no documents, no folders.
use crate::{rect, Rect};
use serde::{Deserialize, Serialize};

/// An app and the place of one window of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// The same name as for pins.
    pub app: String,
    /// The monitor, by a name that is the same tomorrow.
    pub screen: String,
    /// What is seen of the window, as parts of the room for windows on that screen: a half stays a half on another one.
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pub max: bool,
    pub min: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub spots: Vec<Spot>,
}
/// There is a shortcut for each.
pub const WORKSPACES: usize = 9;

impl Spot {
    pub fn of(app: &str, screen: &str, seen: Rect, room: Rect, max: bool, min: bool) -> Spot {
        // As fine as a pixel on any screen, and the same number each time nothing has moved.
        let part = |v: f32, all: f32| (v / all.max(1.0) * 100_000.0).round() / 100_000.0;
        Spot { app: app.into(), screen: screen.into(), x: part(seen.x - room.x, room.w), y: part(seen.y - room.y, room.h), w: part(seen.w, room.w), h: part(seen.h, room.h), max, min }
    }
    /// Its place in this room. `same`: it is on the screen it was on, and may hang over an edge as it did.
    pub fn on(&self, room: Rect, same: bool) -> Rect {
        let (w, h) = (self.w.clamp(0.05, 1.0), self.h.clamp(0.05, 1.0));
        // Enough of it stays in sight to take hold of, and its title is never above the screen.
        let (x, y) = if same { (self.x.clamp(0.05 - w, 0.95), self.y.clamp(0.0, 0.95)) } else { (self.x.clamp(0.0, 1.0 - w), self.y.clamp(0.0, 1.0 - h)) };
        rect((room.x + x * room.w).round(), (room.y + y * room.h).round(), (w * room.w).round(), (h * room.h).round())
    }
}

/// Places that wait for their windows.
#[derive(Clone, Debug, Default)]
pub struct Opening {
    places: Vec<(Spot, isize)>,
    /// Each window once: one that comes back from another virtual desktop stays where it is by then.
    done: Vec<isize>,
}
impl Opening {
    pub fn new(spots: &[Spot]) -> Opening {
        Opening { places: spots.iter().map(|s| (s.clone(), 0)).collect(), done: vec![] }
    }
    /// Go on waiting for what `old` waited for, except for the apps that have new places.
    pub fn keep(&mut self, old: Opening, open: &[(isize, &str)]) {
        let new: Vec<String> = self.places.iter().map(|p| p.0.app.clone()).collect();
        self.done.extend(old.done.into_iter().filter(|h| !open.iter().any(|o| o.0 == *h && new.iter().any(|a| a == o.1))));
        self.places.extend(old.places.into_iter().filter(|p| !new.contains(&p.0.app)));
    }
    /// Give the windows that are `open`, with their apps, the free places of their apps, each place once.
    pub fn take(&mut self, open: &[(isize, &str)]) -> Vec<(isize, Spot)> {
        // A splash screen gives its place back when it goes.
        for p in &mut self.places {
            if !open.iter().any(|o| o.0 == p.1) {
                p.1 = 0;
            }
        }
        let mut out = vec![];
        for (h, app) in open {
            if self.done.contains(h) {
                continue;
            }
            if let Some(p) = self.places.iter_mut().find(|p| p.1 == 0 && p.0.app == *app) {
                p.1 = *h;
                self.done.push(*h);
                out.push((*h, p.0.clone()));
            }
        }
        out
    }
}
/// The apps that have no window yet, each once.
pub fn missing(spots: &[Spot], open: &[(isize, &str)]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for s in spots {
        if !v.contains(&s.app) && !open.iter().any(|o| o.1 == s.app) {
            v.push(s.app.clone());
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: Rect = rect(0.0, 0.0, 1920.0, 1040.0);
    fn spot(app: &str) -> Spot {
        Spot::of(app, "a", rect(100.0, 100.0, 800.0, 600.0), ROOM, false, false)
    }

    #[test]
    fn a_part_of_the_screen_stays_that_part() {
        let big = rect(-3840.0, 200.0, 3840.0, 2080.0);
        for (r, want) in [
            (rect(960.0, 0.0, 960.0, 1040.0), rect(-1920.0, 200.0, 1920.0, 2080.0)),
            (rect(0.0, 520.0, 960.0, 520.0), rect(-3840.0, 1240.0, 1920.0, 1040.0)),
            (rect(640.0, 0.0, 640.0, 1040.0), rect(-2560.0, 200.0, 1280.0, 2080.0)),
        ] {
            let s = Spot::of("x", "a", r, ROOM, false, false);
            assert_eq!(s.on(ROOM, true), r, "on the same screen to the pixel");
            assert_eq!(s.on(big, false), want);
            assert_eq!(Spot::of("x", "b", want, big, false, false).on(ROOM, false), r, "and back");
        }
        let odd = rect(133.0, 77.0, 1211.0, 693.0);
        assert_eq!(Spot::of("x", "a", odd, ROOM, false, false).on(ROOM, true), odd);
    }

    #[test]
    fn it_can_always_be_reached() {
        let off = Spot::of("x", "a", rect(1700.0, 900.0, 800.0, 600.0), ROOM, false, false);
        assert_eq!(off.on(ROOM, true), rect(1700.0, 900.0, 800.0, 600.0), "over the edge as it was");
        let other = off.on(ROOM, false);
        assert!(other.right() <= 1920.0 && other.bottom() <= 1040.0 && other.x >= 0.0 && other.y >= 0.0, "{other:?}");
        let gone = Spot::of("x", "a", rect(-5000.0, -300.0, 800.0, 600.0), ROOM, false, false).on(ROOM, true);
        assert!(gone.right() >= 90.0 && gone.y >= 0.0);
        let huge = Spot::of("x", "a", rect(0.0, 0.0, 5000.0, 3000.0), ROOM, false, false).on(ROOM, false);
        assert_eq!(huge, ROOM);
    }

    #[test]
    fn each_place_is_given_once() {
        let mut o = Opening::new(&[spot("web"), spot("web"), spot("notes")]);
        assert_eq!(o.take(&[(1, "web"), (2, "other")]).iter().map(|x| x.0).collect::<Vec<_>>(), [1]);
        assert!(o.take(&[(1, "web"), (2, "other")]).is_empty());
        assert_eq!(o.take(&[(1, "web"), (3, "web"), (4, "web")]).iter().map(|x| x.0).collect::<Vec<_>>(), [3], "the third stays where it is");
        // The first was a splash screen.
        assert_eq!(o.take(&[(3, "web"), (5, "web"), (6, "notes")]).iter().map(|x| x.0).collect::<Vec<_>>(), [5, 6]);
    }

    #[test]
    fn a_window_that_comes_back_is_left_alone() {
        let mut o = Opening::new(&[spot("web")]);
        assert_eq!(o.take(&[(1, "web")]).len(), 1);
        assert!(o.take(&[]).is_empty() && o.take(&[(1, "web")]).is_empty());
    }

    #[test]
    fn a_workspace_in_between_keeps_what_is_still_to_come() {
        let mut o = Opening::new(&[spot("web"), spot("web"), spot("notes")]);
        o.take(&[(1, "web")]);
        let mut next = Opening::new(&[spot("paint")]);
        next.keep(o, &[(1, "web")]);
        let open = [(1, "web"), (2, "paint"), (3, "notes")];
        assert_eq!(next.take(&open).iter().map(|x| x.0).collect::<Vec<_>>(), [2, 3], "the first has its place already");
        // An app in both goes to where the workspace wants it.
        let mut again = Opening::new(&[spot("notes")]);
        again.keep(next, &open);
        assert_eq!(again.take(&open).iter().map(|x| x.0).collect::<Vec<_>>(), [3]);
    }

    #[test]
    fn an_app_without_a_window_is_started_once() {
        let s = [spot("web"), spot("web"), spot("notes")];
        assert_eq!(missing(&s, &[]), ["web", "notes"]);
        assert_eq!(missing(&s, &[(1, "web")]), ["notes"]);
        assert!(missing(&[], &[]).is_empty());
    }

    #[test]
    fn it_survives_the_file() {
        let w = vec![Workspace { name: "Work".into(), spots: vec![spot("web")] }];
        let t = serde_json::to_string(&w).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Workspace>>(&t).unwrap(), w);
        let more = t.replacen("\"name\"", "\"later\":1,\"name\"", 1);
        assert_eq!(serde_json::from_str::<Vec<Workspace>>(&more).unwrap(), w);
    }
}
