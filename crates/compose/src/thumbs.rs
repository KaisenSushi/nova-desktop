//! Live pictures of other windows, drawn by the window manager on top of everything else in ours.
use smooth_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::*;
use windows_numerics::Matrix3x2;

type Shared = unsafe extern "system" fn(HWND, HWND, u32, *const DWM_THUMBNAIL_PROPERTIES, *mut c_void, *mut *mut c_void, *mut isize) -> HRESULT;

/// Not in the documentation, but what the system's own window switcher is made of. Without it
/// the pictures still work, only their corners are square.
fn shared() -> Option<Shared> {
    unsafe {
        let f = GetProcAddress(GetModuleHandleW(w!("dwmapi.dll")).ok()?, PCSTR(147 as _))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Shared>(f))
    }
}

struct Tree {
    dev: IDCompositionDesktopDevice,
    host: IDCompositionVisual2,
    _target: IDCompositionTarget,
}
impl Tree {
    /// The device is lost when the display or the graphics driver starts over.
    fn valid(&self) -> bool {
        unsafe { self.dev.cast::<IDCompositionDevice>().map_or(true, |d| d.CheckDeviceState().is_ok_and(|ok| ok.as_bool())) }
    }
}

pub struct Thumbs {
    win: HWND,
    tree: Option<Tree>,
    shown: Vec<Pic>,
    /// Fading, and until when.
    going: Vec<(Pic, Instant)>,
    /// Wanted, but the window manager had no picture of them.
    missing: Vec<isize>,
    /// Where the glass is heading, and the point it opened out of.
    to: (f32, f32),
    from: (f32, f32),
}

/// How new pictures come and old ones go: together with the glass they are on.
#[derive(Clone, Copy, Default)]
pub struct Coming {
    pub wait: Duration,
    pub time: Duration,
    /// They open out of this point, from this part of their size, in this time.
    pub zoom: Option<((f32, f32), f32, Duration)>,
    /// How long the ones before them take to fade.
    pub out: Duration,
    /// Those that stay, but at another place or in another size, take this long to get there. The list is then
    /// from the back to the front, and the smaller ones are darker.
    pub glide: Duration,
}
/// The way of the glass: the point it holds on to at its goal, and where that point is until then,
/// as `(seconds, x, y)` with position and speed.
#[derive(Clone, Default)]
pub struct Path {
    pub to: (f32, f32),
    pub steps: Vec<(f32, (f32, f32), (f32, f32))>,
}

/// The same curve as `glass::ease`: how far it is, by a number that runs from 0 to 1 but is not the time.
fn bend(s: f64) -> (f64, f64) {
    let (a, b, c) = (3.0 * (1.0 - s) * (1.0 - s) * s, 3.0 * (1.0 - s) * s * s, s * s * s);
    (a * 0.16 + b * 0.3 + c, a + b + c)
}
/// How far it is at a part of its time.
fn eased(t: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let m = (lo + hi) / 2.0;
        if bend(m).0 < t { lo = m } else { hi = m }
    }
    bend(lo).1
}
fn curve(t: &Tree, from: f32, to: f32, wait: Duration, time: Duration) -> Result<IDCompositionAnimation> {
    let (wait, time) = (wait.as_secs_f64(), time.as_secs_f64());
    let at = |s: f64| {
        let (x, y) = bend(s);
        (wait + time * x, from + (to - from) * y as f32)
    };
    unsafe {
        let a = t.dev.CreateAnimation()?;
        if wait > 0.0 {
            a.AddCubic(0.0, from, 0.0, 0.0, 0.0)?;
        }
        const N: usize = 12;
        for i in 0..N {
            let (p, q) = (at(i as f64 / N as f64), at((i + 1) as f64 / N as f64));
            a.AddCubic(p.0, p.1, (q.1 - p.1) / (q.0 - p.0) as f32, 0.0, 0.0)?;
        }
        a.End(wait + time, to)?;
        Ok(a)
    }
}
/// Through points with a speed each, ending at 0.
fn along(t: &Tree, steps: impl Iterator<Item = (f32, f32, f32)>) -> Result<IDCompositionAnimation> {
    unsafe {
        let a = t.dev.CreateAnimation()?;
        let mut last: Option<(f32, f32, f32)> = None;
        for q in steps {
            if let Some(p) = last {
                let h = q.0 - p.0;
                let d = (q.1 - p.1) / h;
                a.AddCubic(p.0 as f64, p.1, p.2, (3.0 * d - 2.0 * p.2 - q.2) / h, (p.2 + q.2 - 2.0 * d) / (h * h))?;
            }
            last = Some(q);
        }
        a.End(last.map_or(0.0, |l| l.0 as f64), 0.0)?;
        Ok(a)
    }
}
fn fade(t: &Tree, v: &IDCompositionVisual2, from: f32, to: f32, wait: Duration, time: Duration) -> Result<()> {
    let v: IDCompositionVisual3 = v.cast()?;
    unsafe { v.SetOpacity(&curve(t, from, to, wait, time)?) }
}
fn zoom(t: &Tree, v: &IDCompositionVisual2, at: (f32, f32), from: f32, to: f32, time: Duration) -> Result<()> {
    unsafe {
        let s = t.dev.CreateScaleTransform()?;
        s.SetCenterX2(at.0)?;
        s.SetCenterY2(at.1)?;
        let a = curve(t, from, to, Duration::ZERO, time)?;
        s.SetScaleX(&a)?;
        s.SetScaleY(&a)?;
        v.SetTransform(&s)
    }
}

/// Darker or brighter, over a time or at once.
fn light(t: &Tree, v: &IDCompositionVisual2, from: f32, to: f32, time: Duration) -> Result<()> {
    unsafe {
        let e = t.dev.cast::<IDCompositionDevice3>()?.CreateColorMatrixEffect()?;
        for i in 0..3 {
            if time.is_zero() {
                e.SetMatrixElement2(i, i, to)?;
            } else {
                e.SetMatrixElement(i, i, &curve(t, from, to, Duration::ZERO, time)?)?;
            }
        }
        v.SetEffect(&e)
    }
}

struct Pic {
    source: isize,
    /// The place it was given, and the part of it that it fills.
    at: Rect,
    fills: Rect,
    id: isize,
    /// Only with rounded corners. It fades, opens up and moves as one.
    page: Option<IDCompositionVisual2>,
    /// How far it has moved since it was made.
    off: (f32, f32),
    born: Instant,
    how: Coming,
    bright: f32,
    /// Its way to another place and size, once it had one.
    way: Option<Way>,
}
/// From and to: the part of the size it was made in, how far it is from there, and how bright.
#[derive(Clone, Copy)]
struct Way {
    from: [f32; 4],
    to: [f32; 4],
    start: Instant,
    time: Duration,
}
impl Way {
    fn now(&self) -> [f32; 4] {
        let t = if self.time.is_zero() { 1.0 } else { (self.start.elapsed().as_secs_f64() / self.time.as_secs_f64()).min(1.0) };
        let k = eased(t) as f32;
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), tree: None, shown: vec![], going: vec![], missing: vec![], to: (0.0, 0.0), from: (0.0, 0.0) }
    }
    pub fn missing(&self) -> &[isize] {
        &self.missing
    }
    /// Nothing is shown, not even something on its way out.
    pub fn idle(&self) -> bool {
        self.shown.is_empty() && self.going.is_empty()
    }
    pub fn healthy(&self) -> bool {
        self.tree.as_ref().is_none_or(Tree::valid)
    }
    /// The next picture gets a new device.
    pub fn recover(&mut self) {
        self.clear();
        self.tree = None;
    }
    fn tree(&mut self) -> Option<&Tree> {
        if self.tree.is_none() {
            self.tree = unsafe {
                (|| -> Result<Tree> {
                    // Only a device made this way knows effects.
                    let dev: IDCompositionDesktopDevice = DCompositionCreateDevice3(None)?;
                    let _target = dev.CreateTargetForHwnd(self.win, true)?;
                    let host = dev.CreateVisual()?;
                    _target.SetRoot(&host)?;
                    Ok(Tree { dev, host, _target })
                })()
                .ok()
            };
        }
        self.tree.as_ref()
    }
    fn commit(&self) {
        if let Some(t) = &self.tree {
            unsafe {
                let _ = t.dev.Commit();
            }
        }
    }
    /// Show exactly these windows at these places, in pixels of our window. Each is fitted inside its place.
    /// All of them, also those on their way out, travel along with the glass.
    pub fn show(&mut self, list: &[(isize, Rect)], radius: f32, how: Coming, path: &Path) {
        if !self.healthy() {
            self.recover();
        }
        if self.shown.len() == list.len() && self.shown.iter().zip(list).all(|(a, b)| a.source == b.0 && a.at == b.1) {
            return;
        }
        let by = (path.to.0 - self.to.0, path.to.1 - self.to.1);
        let mut old = std::mem::take(&mut self.shown);
        self.missing.clear();
        let most = list.iter().map(|x| x.1.w).fold(1.0, f32::max);
        for (source, at) in list {
            let bright = if how.glide.is_zero() { 1.0 } else { (at.w / most).powi(2) };
            // Starting over makes it blink, so one that has only moved is moved. Rounding to whole
            // pixels may have changed its size by one.
            let same = |p: &Pic| p.source == *source && (p.at.w - at.w).abs() < 1.5 && (p.at.h - at.h).abs() < 1.5;
            let glides = |p: &Pic| !how.glide.is_zero() && p.source == *source && p.page.is_some();
            let pic = match old.iter().position(|p| glides(p) || same(p)) {
                Some(i) if glides(&old[i]) => {
                    let mut p = old.remove(i);
                    if let Some(t) = &self.tree {
                        let _ = p.glide(t, *at, bright, how.glide);
                    }
                    Some(p)
                }
                Some(i) => {
                    let p = old.remove(i);
                    let d = (at.x - p.at.x, at.y - p.at.y);
                    Some(Pic { at: *at, ..p.moved(d) })
                }
                None => {
                    let mut p = self.add(*source, *at, radius, how);
                    if let (Some(p), Some(t)) = (&mut p, &self.tree) {
                        p.bright = bright;
                        if let (Some(v), true) = (&p.page, bright < 1.0) {
                            let _ = light(t, v, bright, bright, Duration::ZERO);
                        }
                    }
                    if let (Some(Pic { page: Some(v), .. }), Some(t)) = (&p, &self.tree) {
                        if !how.time.is_zero() {
                            let _ = fade(t, v, 0.0, 1.0, how.wait, how.time);
                        }
                        if let Some((c, from, time)) = how.zoom.filter(|z| !z.2.is_zero()) {
                            let _ = zoom(t, v, c, from, 1.0, time);
                        }
                    }
                    p
                }
            };
            if pic.is_none() {
                self.missing.push(*source);
            }
            self.shown.extend(pic);
        }
        if let Some(t) = self.tree.as_ref().filter(|_| !how.glide.is_zero()) {
            for v in self.shown.iter().filter_map(|p| p.page.as_ref()) {
                unsafe {
                    let _ = t.host.RemoveVisual(v).and_then(|_| t.host.AddVisual(v, false, None));
                }
            }
        }
        self.going = std::mem::take(&mut self.going).into_iter().map(|(p, t)| (p.moved(by), t)).collect();
        for p in old {
            self.let_go(p.moved(by), how.out, None);
        }
        self.to = path.to;
        if let Some((c, ..)) = how.zoom {
            self.from = c;
        }
        if let Some(t) = &self.tree {
            unsafe {
                let _ = if path.steps.len() < 2 {
                    t.host.SetOffsetX2(0.0).and_then(|_| t.host.SetOffsetY2(0.0))
                } else {
                    let x = along(t, path.steps.iter().map(|s| (s.0, s.1 .0 - path.to.0, s.2 .0)));
                    let y = along(t, path.steps.iter().map(|s| (s.0, s.1 .1 - path.to.1, s.2 .1)));
                    x.and_then(|x| t.host.SetOffsetX(&x)).and_then(|_| y).and_then(|y| t.host.SetOffsetY(&y))
                };
            }
        }
        self.commit();
    }
    /// Fade out, together with the glass if that leaves too and shrinks to this part of its size.
    pub fn leave(&mut self, time: Duration, size: Option<f32>) {
        self.missing.clear();
        if self.shown.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown) {
            self.let_go(p, time, size);
        }
        self.commit();
    }
    fn let_go(&mut self, p: Pic, time: Duration, size: Option<f32>) {
        let (Some(v), Some(t), false) = (&p.page, &self.tree, time.is_zero()) else { return self.drop_pic(p) };
        // It may not have come all the way yet.
        let since = p.born.elapsed().saturating_sub(p.how.wait).as_secs_f64();
        let now = if p.how.time.is_zero() { 1.0 } else { eased((since / p.how.time.as_secs_f64()).min(1.0)) as f32 };
        let _ = fade(t, v, now, 0.0, Duration::ZERO, time);
        // One that has glided has a size of its own already; it only fades.
        if let Some(k) = size.filter(|_| p.way.is_none()) {
            let _ = zoom(t, v, (self.from.0 - p.off.0, self.from.1 - p.off.1), 1.0, k, time);
        }
        self.going.push((p, Instant::now() + time));
    }
    /// Take away what has faded. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        if self.going.iter().any(|g| now >= g.1) {
            let (gone, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.going).into_iter().partition(|g| now >= g.1);
            self.going = still;
            for (p, _) in gone {
                self.drop_pic(p);
            }
            self.commit();
        }
        self.going.iter().map(|g| g.1).min()
    }
    /// Take all away at once.
    pub fn clear(&mut self) {
        self.missing.clear();
        if self.shown.is_empty() && self.going.is_empty() {
            return;
        }
        for p in std::mem::take(&mut self.shown).into_iter().chain(std::mem::take(&mut self.going).into_iter().map(|g| g.0)) {
            self.drop_pic(p);
        }
        self.commit();
    }
    fn drop_pic(&self, p: Pic) {
        unsafe {
            let _ = DwmUnregisterThumbnail(p.id);
            if let (Some(v), Some(t)) = (p.page, &self.tree) {
                let _ = t.host.RemoveVisual(&v);
            }
        }
    }
    fn add(&mut self, src: isize, at: Rect, radius: f32, how: Coming) -> Option<Pic> {
        let win = self.win;
        let source = HWND(src as _);
        unsafe {
            let plain = DwmRegisterThumbnail(win, source).ok()?;
            let size = DwmQueryThumbnailSourceSize(plain).unwrap_or_default();
            if size.cx <= 0 || size.cy <= 0 {
                let _ = DwmUnregisterThumbnail(plain);
                return None;
            }
            let (w, h) = (size.cx as f32, size.cy as f32);
            let k = (at.w / w).min(at.h / h).min(1.0);
            let q = at.center((w * k).round(), (h * k).round());
            let q = rect(q.x.round(), q.y.round(), q.w, q.h);
            // The size is that of what is seen, but the picture begins at the edges around it that nobody sees.
            let (l, t0) = hidden_edge(source, (size.cx, size.cy));
            let whole = RECT { left: 0, top: 0, right: size.cx + 2 * l, bottom: size.cy + t0 + l };
            if let (Some(f), Some(t)) = (shared(), self.tree()) {
                const ENABLE_3D: u32 = 0x400_0000;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                    rcDestination: whole,
                    rcSource: whole,
                    opacity: 255,
                    fVisible: true.into(),
                    ..Default::default()
                };
                let (mut v, mut id) = (std::ptr::null_mut(), 0isize);
                if f(win, source, 2, &p, t.dev.as_raw(), &mut v, &mut id).is_ok() && !v.is_null() {
                    let v = IUnknown::from_raw(v);
                    let k = scale((w, h), at);
                    let all = at.center(w * k, h * k);
                    let (x, y) = (all.x.max(at.x).round(), all.y.max(at.y).round());
                    let seen = rect(x, y, all.right().min(at.right()).round() - x, all.bottom().min(at.bottom()).round() - y);
                    if let Ok(page) = place(t, &v, all, seen, k, radius, (l as f32, t0 as f32)) {
                        let _ = DwmUnregisterThumbnail(plain);
                        return Some(Pic { source: src, at, fills: all, id, page: Some(page), off: (0.0, 0.0), born: Instant::now(), how, bright: 1.0, way: None });
                    }
                    let _ = DwmUnregisterThumbnail(id);
                }
            }
            let p = Pic { source: src, at, fills: q, id: plain, page: None, off: (0.0, 0.0), born: Instant::now(), how, bright: 1.0, way: None };
            p.put();
            Some(p)
        }
    }
}

impl Pic {
    /// Go to another place and size from where it is now, also in the middle of the way before.
    fn glide(&mut self, t: &Tree, at: Rect, bright: f32, time: Duration) -> Result<()> {
        let Some(v) = &self.page else { return Ok(()) };
        let from = self.way.map_or([1.0, self.off.0, self.off.1, self.bright], |w| w.now());
        let size = self.way.map_or(1.0, |w| w.to[0]);
        // Where it was made, from where it is supposed to be.
        let base = ((self.at.x - self.off.0) / size, (self.at.y - self.off.1) / size, self.at.w / size);
        let k = at.w / base.2;
        let to = [k, at.x - base.0 * k, at.y - base.1 * k, bright];
        self.at = at;
        self.off = (to[1], to[2]);
        self.bright = bright;
        let _ = light(t, v, from[3], bright, time);
        self.way = Some(Way { from, to, start: Instant::now(), time });
        unsafe {
            let s = t.dev.CreateScaleTransform()?;
            let size = curve(t, from[0], to[0], Duration::ZERO, time)?;
            s.SetScaleX(&size)?;
            s.SetScaleY(&size)?;
            v.SetTransform(&s)?;
            v.SetOffsetX(&curve(t, from[1], to[1], Duration::ZERO, time)?)?;
            v.SetOffsetY(&curve(t, from[2], to[2], Duration::ZERO, time)?)
        }
    }
    fn moved(mut self, by: (f32, f32)) -> Pic {
        // It may be on its way there.
        if by == (0.0, 0.0) {
            return self;
        }
        self.fills = self.fills.offset(by.0, by.1);
        self.off = (self.off.0 + by.0, self.off.1 + by.1);
        self.put();
        self
    }
    fn put(&self) {
        let q = self.fills;
        unsafe {
            let _ = match &self.page {
                Some(v) => v.SetOffsetX2(self.off.0).and_then(|_| v.SetOffsetY2(self.off.1)),
                None => {
                    let to = RECT { left: q.x as i32, top: q.y as i32, right: q.right() as i32, bottom: q.bottom() as i32 };
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION, rcDestination: to, fVisible: true.into(), ..Default::default() };
                    DwmUpdateThumbnailProperties(self.id, &p)
                }
            };
        }
    }
}

/// How much there is on the left and above of what is seen of a window of that size.
fn hidden_edge(w: HWND, seen: (i32, i32)) -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut r = RECT::default();
        if IsIconic(w).as_bool() {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            if GetWindowPlacement(w, &mut p).is_err() {
                return (0, 0);
            }
            if p.flags.contains(WPF_RESTORETOMAXIMIZED) {
                let edge = GetSystemMetrics(SM_CXSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                return (edge, edge);
            }
            r = p.rcNormalPosition;
        } else if GetWindowRect(w, &mut r).is_err() {
            return (0, 0);
        }
        edge_of((r.right - r.left, r.bottom - r.top), seen)
    }
}
/// As wide on the left as on the right and below; above only where it is maximized.
fn edge_of(whole: (i32, i32), seen: (i32, i32)) -> (i32, i32) {
    let l = (whole.0 - seen.0) / 2;
    // Of another size than it had: nothing can be told from that.
    if !(0..=40).contains(&l) { (0, 0) } else { (l, (whole.1 - seen.1 - l).clamp(0, l)) }
}

/// How large a window is shown. One with nearly the shape of its place fills it and loses a little at
/// the edges, so that no strips stay empty beside it. Any other is shown whole.
fn scale((w, h): (f32, f32), at: Rect) -> f32 {
    let (x, y) = (at.w / w, at.h / h);
    let (fit, fill) = (x.min(y), x.max(y));
    if fill <= 1.0 && fill <= fit * 1.3 {
        fill
    } else {
        fit.min(1.0)
    }
}

/// `at` is where all of the window would be, `seen` the part of that which is shown.
/// `edge`: how far into the picture that begins.
fn place(t: &Tree, v: &IUnknown, at: Rect, seen: Rect, k: f32, radius: f32, edge: (f32, f32)) -> Result<IDCompositionVisual2> {
    let at = at.offset(-edge.0 * k, -edge.1 * k);
    unsafe {
        let v: IDCompositionVisual2 = v.cast()?;
        let _ = v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR);
        let clip = t.dev.CreateRectangleClip()?;
        clip.SetLeft2((seen.x - at.x) / k)?;
        clip.SetTop2((seen.y - at.y) / k)?;
        clip.SetRight2((seen.right() - at.x) / k)?;
        clip.SetBottom2((seen.bottom() - at.y) / k)?;
        let q = radius / k;
        clip.SetTopLeftRadiusX2(q)?;
        clip.SetTopLeftRadiusY2(q)?;
        clip.SetTopRightRadiusX2(q)?;
        clip.SetTopRightRadiusY2(q)?;
        clip.SetBottomLeftRadiusX2(q)?;
        clip.SetBottomLeftRadiusY2(q)?;
        clip.SetBottomRightRadiusX2(q)?;
        clip.SetBottomRightRadiusY2(q)?;
        let page = t.dev.CreateVisual()?;
        page.SetTransform2(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: at.x, M32: at.y })?;
        page.SetClip(&clip)?;
        page.AddVisual(&v, false, None)?;
        // Its size stays; what moves is the visual around it.
        let all = t.dev.CreateVisual()?;
        all.AddVisual(&page, false, None)?;
        t.host.AddVisual(&all, false, None)?;
        Ok(all)
    }
}

impl Drop for Thumbs {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn a_picture_leaves_no_strips_unless_it_would_lose_much() {
        let at = rect(0.0, 0.0, 214.0, 128.0);
        for w in [(1920.0, 1032.0), (1920.0, 1080.0), (1280.0, 800.0)] {
            let k = scale(w, at);
            assert!(w.0 * k >= 213.9 && w.1 * k >= 127.9, "{w:?}");
        }
        let k = scale((400.0, 900.0), at);
        assert!((900.0 * k - 128.0).abs() < 0.1);
        assert_eq!(scale((100.0, 60.0), at), 1.0);
    }

    #[test]
    fn the_edges_nobody_sees_are_found() {
        assert_eq!(edge_of((900, 560), (886, 553)), (7, 0));
        assert_eq!(edge_of((1936, 1037), (1920, 1021)), (8, 8));
        assert_eq!(edge_of((500, 400), (500, 400)), (0, 0));
        assert_eq!((edge_of((160, 28), (886, 553)), edge_of((1936, 1037), (886, 553))), ((0, 0), (0, 0)));
    }
    #[test]
    fn a_card_keeps_its_place_in_the_middle_of_the_way() {
        unsafe {
            let w = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let mut all = Thumbs::new(w.0 as _);
            let t = all.tree().unwrap();
            let at = rect(100.0, 50.0, 160.0, 100.0);
            let mut p = Pic { source: 0, at, fills: at, id: 0, page: Some(t.dev.CreateVisual().unwrap()), off: (0.0, 0.0), born: Instant::now(), how: Coming::default(), bright: 1.0, way: None };
            let seen = |p: &Pic| { let [k, x, y, _] = p.way.unwrap().to; rect(at.x * k + x, at.y * k + y, at.w * k, at.h * k) };
            for to in [rect(300.0, 20.0, 320.0, 200.0), rect(700.0, 50.0, 160.0, 100.0), rect(10.0, 70.0, 80.0, 50.0)] {
                p.glide(t, to, 0.5, Duration::from_millis(200)).unwrap();
                let r = seen(&p);
                assert!((r.x - to.x).abs() < 0.01 && (r.y - to.y).abs() < 0.01 && (r.w - to.w).abs() < 0.01 && (r.h - to.h).abs() < 0.01, "{to:?}");
                let w = p.way.unwrap();
                assert!((w.now()[1] - w.from[1]).abs() < (w.to[1] - w.from[1]).abs(), "it has only just set out");
            }
            t.dev.Commit().unwrap();
            drop(all);
            let _ = DestroyWindow(w);
        }
    }
    #[test]
    fn the_curve_starts_fast_and_arrives() {
        assert!(eased(0.0) < 0.001 && eased(1.0) > 0.999);
        assert!(eased(0.3) > 0.7);
    }

    #[test]
    fn pictures_can_fade_and_open_up() {
        unsafe {
            let w = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let mut all = Thumbs::new(w.0 as _);
            let t = all.tree().unwrap();
            let v = t.dev.CreateVisual().unwrap();
            fade(t, &v, 0.0, 1.0, Duration::from_millis(40), Duration::from_millis(140)).unwrap();
            zoom(t, &v, (5.0, 5.0), 0.93, 1.0, Duration::from_millis(140)).unwrap();
            light(t, &v, 1.0, 0.6, Duration::from_millis(140)).unwrap();
            light(t, &v, 0.6, 0.6, Duration::ZERO).unwrap();
            let x = along(t, [(0.0, -50.0, 0.0), (0.03, -30.0, 900.0), (0.06, 0.0, 0.0)].into_iter()).unwrap();
            t.host.SetOffsetX(&x).unwrap();
            t.dev.Commit().unwrap();
            drop(all);
            let _ = DestroyWindow(w);
        }
    }
}
