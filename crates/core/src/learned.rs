//! What the search has learned: how often something was opened, and what was picked for the letters typed. Both fade.
//! It stays in one file on this computer, and can be cleared in the settings.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// After this long, in seconds, a use counts half.
const HALF: f32 = 14.0 * 86_400.0;
/// More than anyone needs; the most faded ones go first.
const MOST: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Uses {
    n: f32,
    /// When that was so, in Unix seconds.
    at: i64,
}
impl Uses {
    fn now(self, t: i64) -> f32 {
        self.n * 0.5f32.powf((t - self.at).max(0) as f32 / HALF)
    }
    fn add(&mut self, t: i64) {
        *self = Uses { n: self.now(t) + 1.0, at: t };
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Learned {
    uses: BTreeMap<String, Uses>,
    picks: BTreeMap<String, BTreeMap<String, Uses>>,
}
/// What was learned for one text.
pub struct Taste<'a> {
    all: &'a Learned,
    picks: BTreeMap<&'a str, f32>,
    t: i64,
}

fn typed(s: &str) -> String {
    s.split_whitespace().map(|w| w.chars().map(crate::search::fold).collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// Might a line of the Run window hold a password? Such a line is not kept.
pub fn secret(line: &str) -> bool {
    let low = line.to_lowercase();
    let address = low.split_once("://").is_some_and(|(_, rest)| rest.split('/').next().is_some_and(|host| host.contains('@')));
    address || ["pass", "pwd", "token", "secret", "key", "/user", "/u:", "/p:", "-p ", "/rp", "credential", "bearer"].iter().any(|w| low.contains(w))
}

impl Learned {
    /// A path is the same however it is written.
    fn known(&self, what: &str) -> String {
        let what = what.trim_end_matches('\\');
        let path = what.contains(":\\").then(|| self.uses.keys().find(|k| k.to_lowercase() == what.to_lowercase())).flatten();
        path.map_or(what, |k| k.as_str()).to_string()
    }
    pub fn is_empty(&self) -> bool {
        self.uses.is_empty() && self.picks.is_empty()
    }
    pub fn used(&mut self, what: &str, t: i64) {
        self.uses.entry(self.known(what)).or_default().add(t);
        while self.uses.len() > MOST {
            let Some(least) = self.uses.iter().min_by(|a, b| a.1.now(t).total_cmp(&b.1.now(t))).map(|x| x.0.clone()) else { return };
            self.uses.remove(&least);
        }
    }
    /// An app came up, however it was started. What was just counted for being opened from here is not counted twice.
    pub fn seen(&mut self, what: &str, t: i64) -> bool {
        let new = self.uses.get(what).is_none_or(|u| (t - u.at).abs() > 60);
        if new {
            self.used(what, t);
        }
        new
    }
    /// What Windows has counted so far, for a search that knows nobody yet. `n` times, the last one at `at`.
    pub fn begin(&mut self, what: &str, n: u32, at: i64) {
        self.uses.insert(what.into(), Uses { n: n.min(10) as f32, at });
    }
    pub fn picked(&mut self, query: &str, what: &str, t: i64) {
        let q = typed(query);
        if q.is_empty() {
            return;
        }
        let what = self.known(what);
        self.picks.entry(q).or_default().entry(what).or_default().add(t);
        while self.picks.len() > MOST {
            let best = |v: &BTreeMap<String, Uses>| v.values().map(|u| u.now(t)).fold(0.0, f32::max);
            let Some(least) = self.picks.iter().min_by(|a, b| best(a.1).total_cmp(&best(b.1))).map(|x| x.0.clone()) else { return };
            self.picks.remove(&least);
        }
    }
    pub fn taste(&self, query: &str, t: i64) -> Taste<'_> {
        let q = typed(query);
        let mut picks: BTreeMap<&str, f32> = BTreeMap::new();
        if !q.is_empty() {
            // On the way to what was typed before, half of it counts already.
            for (text, v) in self.picks.range(q.clone()..).take_while(|p| p.0.starts_with(&q)) {
                for (what, u) in v {
                    let n = picks.entry(what).or_default();
                    *n = n.max(u.now(t) * if *text == q { 1.0 } else { 0.5 });
                }
            }
        }
        Taste { all: self, picks, t }
    }
    /// What was opened and begins with `kind`, the most used first, without that beginning.
    pub fn most_used<'a>(&'a self, kind: &str, t: i64) -> Vec<&'a str> {
        let mut v: Vec<_> = self.uses.iter().filter_map(|(k, u)| Some((k.strip_prefix(kind)?, u.now(t)))).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.into_iter().map(|x| x.0).collect()
    }
}
impl Taste<'_> {
    /// What to add to the score of a name. The steps between the kinds of matches there are 200 (see `search::score`): how often
    /// something is used never makes up for one, picking it again and again for the same letters does.
    pub fn bonus(&self, what: &str) -> i32 {
        let grown = |n: f32, most: f32, left: f32| most * (1.0 - left.powf(n));
        let used = self.all.uses.get(what).map_or(0.0, |u| grown(u.now(self.t), 90.0, 0.7));
        let picked = self.picks.get(what).map_or(0.0, |n| grown(*n, 170.0, 0.4));
        (used + picked).round() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::score;
    const DAY: i64 = 86_400;

    fn first<'a>(l: &Learned, q: &str, names: &[&'a str], t: i64) -> &'a str {
        let taste = l.taste(q, t);
        names.iter().filter_map(|n| Some((score(q, n)? + taste.bonus(n), *n))).max_by_key(|x| x.0).unwrap().1
    }
    #[test]
    fn what_is_used_more_comes_first_among_equals() {
        let (mut l, apps) = (Learned::default(), ["Notepad", "Notion"]);
        assert_eq!(first(&l, "not", &apps, 0), "Notion", "the shorter name");
        for _ in 0..3 {
            l.used("Notepad", 0);
        }
        assert_eq!(first(&l, "not", &apps, 0), "Notepad");
    }
    #[test]
    fn a_pick_is_remembered_for_what_was_typed() {
        let (mut l, apps) = (Learned::default(), ["Steam", "Stremio", "Store"]);
        l.picked("st", "Stremio", 0);
        assert_eq!(first(&l, "st", &apps, DAY), "Stremio");
        assert_eq!(first(&l, "s", &apps, DAY), "Stremio", "and on the way there");
        assert_ne!(first(&l, "sto", &apps, DAY), "Stremio");
        l.picked("St ", "Store", DAY);
        l.picked("ST", "Store", 2 * DAY);
        assert_eq!(first(&l, "st", &apps, 2 * DAY), "Store", "the habit can change");
    }
    #[test]
    fn a_clearly_better_name_wins() {
        let mut l = Learned::default();
        for d in 0..60 {
            l.used("Microsoft Edge", d * DAY);
            l.used("Photoshop", d * DAY);
        }
        // The beginning of the name against the beginning of its second word, and against letters inside of it.
        assert_eq!(first(&l, "ed", &["Microsoft Edge", "Editor"], 60 * DAY), "Editor");
        assert_eq!(first(&l, "shop", &["Photoshop", "Shopping list"], 60 * DAY), "Shopping list");
        // Only somebody who picks it every time for these letters wants it all the same,
        for d in 0..5 {
            l.picked("ed", "Microsoft Edge", (55 + d) * DAY);
        }
        assert_eq!(first(&l, "ed", &["Microsoft Edge", "Editor"], 60 * DAY), "Microsoft Edge");
        // and nothing gets past letters inside of a word against the beginning of the name.
        for _ in 0..50 {
            l.picked("shop", "Photoshop", 60 * DAY);
        }
        assert_eq!(first(&l, "shop", &["Photoshop", "Shopping list"], 60 * DAY), "Shopping list");
    }
    #[test]
    fn a_path_is_one_however_it_is_written_and_secrets_are_none_of_our_business() {
        let mut l = Learned::default();
        l.used(r"file:C:\Docs\Report.docx", 0);
        l.used(r"file:c:\docs\report.docx", 0);
        l.used("folder:C:\\dev\\", 0);
        assert_eq!(l.most_used("file:", 0), [r"C:\Docs\Report.docx"]);
        assert_eq!(l.most_used("folder:", 0), [r"C:\dev"]);
        for s in [r"net use Z: \\nas\x /user:me Hunter2", "app --token abc", "https://me:pw@host/x", "mysql -p x", "runas /savecred PASSWORD"] {
            assert!(secret(s), "{s}");
        }
        assert!(!["ping -t 1.1.1.1", "notepad", r"C:\Windows", "https://example.com/a@b"].iter().any(|s| secret(s)));
    }
    #[test]
    fn the_first_search_knows_what_windows_has_counted() {
        let mut l = Learned::default();
        l.begin("Discord", 500, 99 * DAY);
        l.begin("Disk Cleanup", 1, 0);
        assert_eq!(first(&l, "d", &["Disk Cleanup", "Discord", "Dev Home"], 100 * DAY), "Discord");
    }
    #[test]
    fn an_app_counts_once_however_it_was_opened() {
        let mut l = Learned::default();
        l.used("a", 100);
        assert!(!l.seen("a", 105), "that was its window");
        assert!(l.seen("a", 1000) && l.seen("b", 1000));
        assert_eq!(l.most_used("", 1000), ["a", "b"]);
    }
    #[test]
    fn habits_fade() {
        let mut l = Learned::default();
        for _ in 0..8 {
            l.used("old", 0);
        }
        l.used("new", 120 * DAY);
        let taste = l.taste("", 120 * DAY);
        assert!(taste.bonus("new") > taste.bonus("old") && taste.bonus("never") == 0);
        assert_eq!(l.most_used("", 120 * DAY), ["new", "old"]);
        // A clock that was set back does no harm.
        assert!(l.taste("", -DAY).bonus("old") <= 90);
    }
    #[test]
    fn it_stays_small_and_survives_the_file() {
        let mut l = Learned::default();
        l.used("kept", 1000 * DAY);
        for i in 0..MOST as i64 + 50 {
            l.used(&format!("x{i}"), i);
            l.picked(&format!("q{i}"), "x", i);
        }
        assert_eq!((l.uses.len(), l.picks.len()), (MOST, MOST));
        assert!(l.uses.contains_key("kept"));
        let back: Learned = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back.uses.len(), MOST);
        assert!(serde_json::from_str::<Learned>("{}").unwrap().is_empty());
    }
}
