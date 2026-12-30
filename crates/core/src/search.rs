//! Ranking for Start and Alt+Tab: accent-blind, forgiving, and fast enough to run on every key.

pub fn fold(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'ą' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' => 'a',
        'ć' | 'ç' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'ę' | 'é' | 'è' | 'ê' | 'ë' | 'ě' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ł' | 'ľ' | 'ĺ' => 'l',
        'ń' | 'ñ' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ő' => 'o',
        'ř' | 'ŕ' => 'r',
        'ś' | 'š' | 'ß' | 'ș' | 'ş' => 's',
        'ť' | 'ț' | 'ţ' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' => 'u',
        'ź' | 'ż' | 'ž' => 'z',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}

/// Higher is better; `None` when `query` does not match. Every query word must match somewhere.
pub fn score(query: &str, name: &str) -> Option<i32> {
    let name: Vec<char> = name.chars().collect();
    let low: Vec<char> = name.iter().map(|&c| fold(c)).collect();
    let start = |i: usize| i == 0 || !low[i - 1].is_alphanumeric() || (name[i].is_uppercase() && name[i - 1].is_lowercase()) || (low[i].is_ascii_digit() && !low[i - 1].is_ascii_digit());
    let mut total = 0;
    let mut any = false;
    for word in query.split_whitespace() {
        any = true;
        let q: Vec<char> = word.chars().map(fold).collect();
        total += word_score(&q, &low, &start)?;
    }
    any.then_some(total - (low.len() as i32) / 4)
}

fn word_score(q: &[char], low: &[char], start: &dyn Fn(usize) -> bool) -> Option<i32> {
    let n = q.len();
    if n > low.len() {
        return None;
    }
    let mut best: Option<i32> = None;
    for i in 0..=low.len() - n {
        if low[i..i + n] == *q {
            let s = if i == 0 && n == low.len() {
                1000
            } else if i == 0 {
                800
            } else if start(i) {
                600
            } else {
                300 - i.min(40) as i32
            };
            best = best.max(Some(s + n as i32 * 4));
        }
    }
    if best.is_some() {
        return best;
    }
    // Initials: "vsc" finds Visual Studio Code.
    let initials: Vec<char> = (0..low.len()).filter(|&i| low[i].is_alphanumeric() && start(i)).map(|i| low[i]).collect();
    if n >= 2 && initials.starts_with(q) {
        return Some(500 + n as i32 * 4);
    }
    // Letters in order, starting at a word, without big holes.
    if n < 3 {
        return None;
    }
    (0..low.len())
        .filter(|&i| low[i] == q[0] && start(i))
        .filter_map(|s| {
            let (mut at, mut gaps) = (s, 0i32);
            for &c in &q[1..] {
                let next = low[at + 1..].iter().position(|&x| x == c)?;
                gaps += next as i32;
                at += next + 1;
            }
            (gaps <= n as i32).then_some(200 - gaps * 15)
        })
        .max()
}

/// `yt lofi` and friends. Returns the label and the address.
pub fn shortcut(query: &str) -> Option<(&'static str, String)> {
    let (key, rest) = query.trim().split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    let (name, base) = match key.to_lowercase().as_str() {
        "yt" => ("YouTube", "https://www.youtube.com/results?search_query="),
        "gh" => ("GitHub", "https://github.com/search?q="),
        "wiki" | "w" => ("Wikipedia", "https://en.wikipedia.org/w/index.php?search="),
        "maps" => ("Google Maps", "https://www.google.com/maps/search/"),
        "so" => ("Stack Overflow", "https://stackoverflow.com/search?q="),
        "crates" => ("crates.io", "https://crates.io/search?q="),
        _ => return None,
    };
    Some((name, format!("{base}{}", encode(rest))))
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `example.com/x` typed into search is an address, `file.txt` is not.
pub fn as_url(q: &str) -> Option<String> {
    let q = q.trim();
    if q.contains(char::is_whitespace) {
        return None;
    }
    if ["https://", "http://"].iter().any(|s| q.get(..s.len()).is_some_and(|b| b.eq_ignore_ascii_case(s))) {
        return (q.len() > 10).then(|| q.to_string());
    }
    let host = q.split(['/', '?', '#']).next()?;
    let (host, port) = host.split_once(':').unwrap_or((host, "443"));
    let tld = host.rsplit('.').next()?.to_ascii_lowercase();
    let known = ["com", "org", "net", "io", "dev", "pl", "eu", "de", "uk", "app", "ai", "gg", "tv", "me", "co", "gov", "edu", "xyz", "rs"];
    (host.contains('.') && !host.starts_with('.') && !host.contains('@') && port.parse::<u16>().is_ok() && known.contains(&tld.as_str())).then(|| format!("https://{q}"))
}

/// `*` stands for anything, `?` for one letter; `text` is in lower case already.
fn like(pattern: &[char], text: &[char]) -> bool {
    let (mut p, mut t) = (0, 0);
    // The last star, and up to where it reaches so far. Going back to an earlier one is never needed.
    let mut star = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == '?' || *c == text[t] => (p, t) = (p + 1, t + 1),
            _ => {
                let Some((at, to)) = star else { return false };
                star = Some((at, to + 1));
                (p, t) = (at + 1, to + 1);
            }
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}
/// What the search is to leave out. A pattern is about a name, or about a whole path if there is a `\\` in it.
#[derive(Clone, Debug, Default)]
pub struct Hidden(Vec<(bool, Vec<char>)>);
impl Hidden {
    pub const fn none() -> Hidden {
        Hidden(vec![])
    }
    pub fn new(patterns: &[String]) -> Hidden {
        Hidden(patterns.iter().map(|p| p.trim().trim_end_matches('\\').to_lowercase()).filter(|p| !p.is_empty()).map(|p| (p.contains('\\'), p.chars().collect())).collect())
    }
    pub fn name(&self, name: &str) -> bool {
        !self.0.is_empty() && {
            let t: Vec<char> = name.to_lowercase().chars().collect();
            self.0.iter().any(|(path, p)| !path && like(p, &t))
        }
    }
    /// A file is hidden with the folder it is in.
    pub fn path(&self, path: &str) -> bool {
        !self.0.is_empty() && {
            let t: Vec<char> = path.to_lowercase().chars().collect();
            path.split('\\').any(|n| self.name(n)) || self.0.iter().any(|(whole, p)| *whole && (like(p, &t) || like(&[p.as_slice(), &['\\', '*']].concat(), &t)))
        }
    }
}

/// What a letter in front of the query narrows the search to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Only {
    All,
    Files,
    Settings,
    Apps,
    Commands,
}
/// `f`, `s`, `a` and a space, or `>`; then what is looked for.
pub fn only(query: &str) -> (Only, &str) {
    let q = query.trim();
    let kind = |k: &str| match k {
        "f" | "F" => Some(Only::Files),
        "s" | "S" => Some(Only::Settings),
        "a" | "A" => Some(Only::Apps),
        _ => None,
    };
    if let Some(rest) = q.strip_prefix('>').map(str::trim).filter(|r| !r.is_empty()) {
        return (Only::Commands, rest);
    }
    q.split_once(' ').and_then(|(k, rest)| Some((kind(k)?, rest.trim()))).unwrap_or((Only::All, q))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Option<&'a str> {
        names.iter().filter_map(|n| score(q, n).map(|s| (s, *n))).max_by_key(|x| x.0).map(|x| x.1)
    }
    #[test]
    fn ranks() {
        let apps = ["Visual Studio Code", "Discord", "Disk Cleanup", "Microsoft Edge", "Settings", "Źródło", "Paint 3D", "Notepad++", "Steam"];
        assert_eq!(best("disc", &apps), Some("Discord"));
        assert_eq!(best("vsc", &apps), Some("Visual Studio Code"));
        assert_eq!(best("code", &apps), Some("Visual Studio Code"));
        assert_eq!(best("zrodlo", &apps), Some("Źródło"));
        assert_eq!(best("edge mic", &apps), Some("Microsoft Edge"));
        assert_eq!(best("dscrd", &apps), Some("Discord"));
        assert_eq!(best("qqq", &apps), None);
        assert_eq!(best("", &apps), None);
        assert!(score("steam", "Steam") > score("steam", "Steam Support Center"));
    }
    #[test]
    fn patterns_hide_names_folders_and_paths() {
        let h = Hidden::new(&["*.log".into(), "node_modules".into(), r"C:\Old*\Secret".into(), "  ".into(), "a**b?".into(), "private\\".into()]);
        for p in [r"C:\x\Setup.LOG", r"C:\x\node_modules\y\z.js", r"C:\Old stuff\secret", r"C:\Old\Secret\a.txt", r"C:\axxbc", r"C:\Private\a.txt"] {
            assert!(h.path(p), "{p}");
        }
        for p in [r"C:\x\logs.txt", r"C:\x\my node_modules.txt", r"C:\Secret\a.txt", r"C:\axxb"] {
            assert!(!h.path(p), "{p}");
        }
        assert!(h.name("x.log") && !h.name("Notepad") && !Hidden::new(&[]).path("x.log"));
        // Nothing that is typed as a pattern may take long.
        assert!(!Hidden::new(&["*a".repeat(40) + "b"]).name(&"a".repeat(3000)));
        assert!(Hidden::new(&["*a*b*".into()]).name("xxabab") && !Hidden::new(&["*a?".into()]).name("ba"));
    }
    #[test]
    fn a_letter_narrows_the_search() {
        assert_eq!(only("f my report "), (Only::Files, "my report"));
        assert_eq!(only("S night"), (Only::Settings, "night"));
        assert_eq!(only("a disc"), (Only::Apps, "disc"));
        assert_eq!((only(">lock"), only("> lock")), ((Only::Commands, "lock"), (Only::Commands, "lock")));
        for q in ["f", "a ", "steam", "fx tool", ">", "yt a b"] {
            assert_eq!(only(q), (Only::All, q.trim()), "{q}");
        }
    }
    #[test]
    fn accents_need_not_be_typed() {
        for (typed, name) in
            [("priklad", "Příklad"), ("tazky", "Ťažký"), ("dabel", "Ďábel"), ("lubica", "Ľubica"), ("erzsebet furdo", "Erzsébet Fürdő"), ("stiri tari", "Știri Țări"), ("dorde", "Đorđe")]
        {
            assert!(score(typed, name).is_some(), "{typed}");
            assert_eq!(score(typed, name), score(name, name), "{typed}");
        }
    }
    #[test]
    fn urls_and_shortcuts() {
        assert_eq!(as_url("github.com/x").as_deref(), Some("https://github.com/x"));
        assert_eq!(as_url("notes.txt"), None);
        assert_eq!(as_url("hello world.com"), None);
        for q in ["GITHUB.COM", "example.com:8443/x", "example.com?q=a.b", "example.com#top"] {
            assert_eq!(as_url(q), Some(format!("https://{q}")));
        }
        assert_eq!(as_url("HTTPS://Example.com").as_deref(), Some("HTTPS://Example.com"));
        for q in ["ola@example.com", "example.com:x", "example.com:", "example.com:99999", "notes.txt?a.com", ".com:80", "https://"] {
            assert_eq!(as_url(q), None, "{q}");
        }
        assert_eq!(shortcut("yt lo fi").unwrap().1, "https://www.youtube.com/results?search_query=lo%20fi");
        assert_eq!(encode("zażółć"), "za%C5%BC%C3%B3%C5%82%C4%87");
    }
}
