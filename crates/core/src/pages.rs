//! The list Windows keeps of everything in its settings, with the words it is searched by.
use crate::search::{fold, score};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    /// Other words for it.
    pub words: Vec<String>,
    /// An address, or a line as in the Run window.
    pub link: String,
    pub glyph: Option<char>,
    /// The letters in all of that, see `letters`.
    #[serde(skip)]
    pub letters: u64,
}

/// The list as it is kept between two starts.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Which files it is from, and in which language.
    pub stamp: String,
    pub pages: Vec<Page>,
}

/// Which letters there are: what is missing here need not be looked for.
fn letters(s: &str) -> u64 {
    s.chars().map(fold).filter(|c| !c.is_whitespace()).fold(0, |m, c| m | 1 << match c {
        'a'..='z' => c as u32 - 'a' as u32,
        '0'..='9' => c as u32 - '0' as u32 + 26,
        _ => 36 + c as u32 % 28,
    })
}

fn tags<'a>(s: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let mut rest = s;
    std::iter::from_fn(move || {
        let from = rest.find(&open)? + open.len();
        let to = from + rest[from..].find(&close)?;
        let found = &rest[from..to];
        rest = &rest[to + close.len()..];
        Some(found.trim())
    })
}
fn plain(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Of the addresses of a page the one that says most about this entry, else the first.
fn address(ids: &str, about: &str) -> Option<String> {
    let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let about = bare(about);
    let ids = || ids.split(';').map(str::trim).filter(|i| !i.is_empty());
    let best = ids().filter(|i| about.contains(&bare(i))).max_by_key(|i| i.len()).or(ids().next())?;
    Some(format!("ms-settings:{best}"))
}
/// How the panels of old and the pages of Windows Security are opened.
fn panel(link: &str, file: &str) -> Option<String> {
    if file.starts_with("Defender") {
        return Some("windowsdefender:".into());
    }
    if link.starts_with("Microsoft.") && !link.contains(char::is_whitespace) {
        return Some(format!("control.exe /name {link}"));
    }
    let low = link.to_lowercase();
    let line = ["%windir%\\system32\\", "%systemroot%\\system32\\"].iter().find_map(|p| low.starts_with(p).then(|| &link[p.len()..]))?;
    // The troubleshooters are gone from Windows, only their entries are not.
    (!line.to_lowercase().starts_with("msdt")).then(|| line.to_string())
}

/// The entries that can be opened. Their names still are references, which `finish` wants resolved.
pub fn read(xml: &str) -> Vec<Page> {
    xml.split("<SearchableContent").skip(1).filter_map(|e| {
        // For servers, domains and hardware that may not be there.
        if e.contains("<Condition>") {
            return None;
        }
        let one = |name| tags(e, name).next();
        let file = one("Filename")?;
        let link = match (one("PolicyIds"), one("DeepLink")) {
            // Which one it is, `finish` can tell from the name.
            (Some(ids), _) => format!("?{ids}?{file} {}", tags(e, "PageID").collect::<String>()),
            (_, Some(l)) => panel(&plain(l), file)?,
            _ => return None,
        };
        let glyph = one("Glyph").filter(|_| one("FontFamily") == Some("Segoe Fluent Icons"));
        let glyph = glyph.and_then(|g| match g.strip_prefix("&#x") {
            Some(h) => u32::from_str_radix(h.trim_end_matches(';'), 16).ok().and_then(char::from_u32),
            None => g.chars().next(),
        });
        Some(Page { title: plain(one("Description")?), words: one("HighKeywords").map(plain).into_iter().collect(), link, glyph, letters: 0 })
    }).collect()
}
/// `name`: the text a reference stands for. Everything is there once.
pub fn finish(raw: Vec<Page>, name: impl Fn(&str) -> Option<String>) -> Vec<Page> {
    let mut seen = std::collections::HashSet::new();
    raw.into_iter().filter_map(|p| {
        let title = name(&p.title).map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !t.starts_with('@'))?;
        let link = match p.link.strip_prefix('?').and_then(|l| l.split_once('?')) {
            Some((ids, about)) => address(ids, &format!("{about} {title}"))?,
            None => p.link.clone(),
        };
        if !seen.insert(title.to_lowercase()) {
            return None;
        }
        let words = p.words.iter().filter_map(|w| name(w)).flat_map(|w| w.split(';').map(|x| x.trim().to_string()).collect::<Vec<_>>()).filter(|w| !w.is_empty() && !w.starts_with('@')).collect();
        Some(Page { title, words, link, ..p })
    }).collect()
}
/// Before they are searched for the first time.
pub fn prepare(v: &mut [Page]) {
    for p in v {
        p.letters = p.words.iter().fold(letters(&p.title), |m, w| m | letters(w));
    }
}

/// The best answers, at most `max`. Only beginnings of words count: with so many names, letters in the middle find anything.
/// `bonus` is what habit adds.
pub fn find<'a>(pages: &'a [Page], query: &str, max: usize, bonus: impl Fn(&Page) -> i32) -> Vec<(i32, &'a Page)> {
    let (need, words) = (letters(query), query.split_whitespace().count() as i32);
    let good = |s: &i32| *s >= 480 * words;
    // Two letters begin a synonym of nearly everything.
    let deep = query.trim().chars().count() > 2;
    let mut v: Vec<_> = pages.iter().filter(|p| need & !p.letters == 0).filter_map(|p| {
        let title = score(query, &p.title).filter(good);
        let other = || p.words.iter().filter_map(|w| score(query, w).filter(good)).max().map(|s| 500 * words + (s - 480 * words) / 10); // in their order, but never before a name
        let s = title.max(if deep { other() } else { None })?;
        Some((s + bonus(p), p))
    }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.title.len().cmp(&b.1.title.len())));
    v.truncate(max);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<PCSettings>
      <SearchableContent><Filename>AAA_SystemSettings_Display_BlueLight</Filename><ApplicationInformation><FontFamily>Segoe Fluent Icons</FontFamily><Glyph>&#xE793;</Glyph></ApplicationInformation>
        <PolicyIds>display;display-advanced;nightlight</PolicyIds><Description>@night</Description><HighKeywords>@nightwords</HighKeywords></SearchableContent>
      <SearchableContent IncludeWithFeature="X"><Filename>AAA_Again</Filename><PolicyIds>display</PolicyIds><Description>@night</Description></SearchableContent>
      <SearchableContent><Filename>Classic_{1}</Filename><DeepLink>Microsoft.PhoneAndModem</DeepLink><Description>@phone</Description></SearchableContent>
      <SearchableContent><Filename>Classic_{2}</Filename><DeepLink>%windir%\system32\rundll32.exe shell32.dll,Control_RunDLL a.cpl</DeepLink><Description>@run</Description></SearchableContent>
      <SearchableContent><Filename>Classic_{3}</Filename><DeepLink>%windir%\system32\msdt.exe -id X</DeepLink><Description>@gone</Description></SearchableContent>
      <SearchableContent><Filename>Classic_{4}</Filename><DeepLink>Microsoft.Domain</DeepLink><Condition>shcond://v1#IsServer;1</Condition><Description>@server</Description></SearchableContent>
      <SearchableContent><Filename>AAA_NoWay</Filename><Description>@noway</Description></SearchableContent>
      <SearchableContent><Filename>AAA_Mouse</Filename><PolicyIds>mousetouchpad</PolicyIds><Description>@missing</Description></SearchableContent>
    </PCSettings>"#;
    fn pages() -> Vec<Page> {
        let mut v = finish(read(XML), |r| match r {
            "@night" => Some("Night light settings".into()),
            "@nightwords" => Some("blue light;warm colors; sleep better".into()),
            "@phone" => Some("Phone and modem".into()),
            "@run" => Some("Internet options".into()),
            "@missing" => None,
            r => Some(r[1..].into()),
        });
        prepare(&mut v);
        v
    }
    #[test]
    fn the_list_of_windows_is_understood() {
        let v = pages();
        let all: Vec<_> = v.iter().map(|p| (p.title.as_str(), p.link.as_str())).collect();
        assert_eq!(all, [("Night light settings", "ms-settings:nightlight"), ("Phone and modem", "control.exe /name Microsoft.PhoneAndModem"), ("Internet options", "rundll32.exe shell32.dll,Control_RunDLL a.cpl")]);
        assert_eq!((v[0].glyph, v[0].words.len()), (Some('\u{E793}'), 3));
        assert_eq!(address("a9;recall", "nothing alike").as_deref(), Some("ms-settings:a9"));
        assert!(read("").is_empty() && read("<SearchableContent><Filename>x").is_empty());
    }
    #[test]
    fn they_are_found_by_name_and_by_other_words() {
        let v = pages();
        let f = |q: &str| find(&v, q, 3, |_| 0).iter().map(|x| x.1.title.clone()).collect::<Vec<_>>();
        assert_eq!(f("night"), ["Night light settings"]);
        assert_eq!(f("warm col"), ["Night light settings"]);
        assert_eq!(f("modem"), ["Phone and modem"]);
        let mut two = vec![Page { title: "Cursor".into(), words: vec!["mouse".into()], ..Default::default() }, Page { title: "My mouse".into(), ..Default::default() }];
        prepare(&mut two);
        assert_eq!(find(&two, "mouse", 1, |_| 0)[0].1.title, "My mouse");
        assert!(f("ight").is_empty() && f("zzz").is_empty() && f("bl").is_empty());
        assert_eq!(find(&v, "o", 1, |p| (p.title == "Internet options") as i32 * 50).len(), 1);
    }
}
