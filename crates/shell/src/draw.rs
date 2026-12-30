//! Drawing on a screenshot: the picture in the middle of a dimmed screen, and a row of tools below it.
//! It has a thread and a window of its own, so nothing else waits for it.
use crate::ui::g;
use smooth_compose::Painter;
use smooth_core::color::{rgb, Palette};
use smooth_core::i18n::tr;
use smooth_core::ink::{Area, Canvas, Tool};
use smooth_core::{rect, Rect};
use smooth_platform::wins::DRAWING;
use smooth_platform::{clipboard, image, util};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::Relaxed;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const COLOURS: [u32; 6] = [0xff3b30, 0xffcc00, 0x34c759, 0x0a84ff, 0xffffff, 0x000000];
const TOOLS: usize = Tool::ALL.len();
const UNDO: usize = TOOLS + COLOURS.len();
const SAVE: usize = UNDO + 1;
const COPY: usize = SAVE + 1;
const CLOSE: usize = COPY + 1;
const COUNT: usize = CLOSE + 1;
const PAD: f32 = 10.0;
const TALL: f32 = 76.0;

/// Where each button is, in units of the interface, and how wide all of it is.
fn places() -> ([Rect; COUNT], f32) {
    let mut x = PAD + 8.0;
    let all = std::array::from_fn(|i| {
        if i == TOOLS || i == UNDO {
            x += 13.0;
        }
        let w = if (TOOLS..UNDO).contains(&i) { 30.0 } else { 40.0 };
        let r = rect(x, PAD + 8.0, w, 40.0);
        x += w;
        r
    });
    (all, x + 8.0 + PAD)
}

/// One row of buttons: as they are, under the pointer, or chosen.
fn row(p: &Painter, c: &Palette, y: f32, state: usize) {
    let (all, w) = places();
    let a = rect(PAD, y + PAD, w - 2.0 * PAD, 56.0);
    for i in 1..=8 {
        let d = i as f32;
        p.fill(rect(a.x - d, a.y + 2.0 - d, a.w + 2.0 * d, a.h + 2.0 * d), 20.0 + d, rgb(0).alpha(0.026));
    }
    p.fill(a, 20.0, c.solid);
    p.stroke(a, 20.0, 1.0, c.text.alpha(0.17));
    for x in [all[TOOLS].x - 7.0, all[UNDO].x - 7.0] {
        p.fill(rect(x, a.y + 18.0, 1.0, 20.0), 0.0, c.text.alpha(0.17));
    }
    for (i, r) in all.into_iter().enumerate() {
        let r = r.offset(0.0, y);
        if (TOOLS..UNDO).contains(&i) {
            let col = rgb(COLOURS[i - TOOLS]);
            p.circle(r.cx(), r.cy(), if state == 1 { 9.5 } else { 8.0 }, col);
            p.ring(r.cx(), r.cy(), 8.0, 1.0, 1.0, c.text.alpha(0.3), c.text);
            if state == 2 {
                p.ring(r.cx(), r.cy(), 12.0, 1.8, 1.0, c.text, c.text);
            }
            continue;
        }
        let b = r.inset(2.0, 2.0);
        let ink = if state == 2 {
            p.fill(b, 12.0, c.accent);
            c.on_accent
        } else {
            if state == 1 {
                p.fill(b, 12.0, c.track);
            }
            c.text
        };
        let (x, y) = (r.cx(), r.cy());
        match i {
            0 => p.icon_mid(g::EDIT, r, 17.0, ink),
            1 => {
                p.fill(rect(x - 8.0, y + 4.0, 16.0, 5.0), 2.0, ink.alpha(0.45));
                p.polygon(&[(x - 4.0, y + 3.0), (x + 3.0, y - 8.0), (x + 7.0, y - 5.0), (x + 1.0, y + 3.0)], 1.4, ink);
            }
            2 => {
                p.polygon(&[(x - 7.0, y + 7.0), (x + 6.0, y - 6.0)], 1.7, ink);
                p.polygon(&[(x - 1.0, y - 7.0), (x + 7.0, y - 7.0), (x + 7.0, y + 1.0)], 1.0, ink);
            }
            3 => p.stroke(rect(x - 8.0, y - 7.0, 16.0, 14.0), 2.5, 1.7, ink),
            4 => {
                for (n, m) in (0..9).map(|k| (k % 3, k / 3)) {
                    let q = rect(x - 8.0 + n as f32 * 5.6, y - 8.0 + m as f32 * 5.6, 4.8, 4.8);
                    p.fill(q, 1.0, ink.alpha(if (n + m) % 2 == 0 { 1.0 } else { 0.4 }));
                }
            }
            UNDO => p.icon_mid('\u{E7A7}', r, 16.0, ink),
            SAVE => p.icon_mid('\u{E74E}', r, 16.0, ink),
            COPY => p.icon_mid(g::COPY, r, 16.0, ink),
            _ => p.cross(x, y, 5.0, 1.5, ink),
        }
    }
}

/// For a look at it without a window.
pub fn sample(p: &Painter, c: &Palette) {
    (0..3).for_each(|i| row(p, c, i as f32 * TALL, i));
}
pub fn sample_size() -> (f32, f32) {
    (places().1, 3.0 * TALL)
}

struct Bar {
    w: i32,
    h: i32,
    k: f32,
    atlas: Vec<u8>,
}
struct Place {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// The tools in the colours of now, for the screen with the pointer. Only the thread with the graphics can make them.
pub struct Ready(Bar, Place, Option<crate::jobs::Link>, bool);
pub fn ready(app: &crate::app::App) -> Option<Ready> {
    let mut r = prepare(&app.gfx, &app.st.pal, &app.screen(app.here())?.m)?;
    r.2 = Some(app.link.clone());
    r.3 = app.st.general().own_files;
    Some(r)
}
pub fn prepare(gfx: &smooth_compose::Gfx, pal: &Palette, m: &util::Monitor) -> Option<Ready> {
    let k = m.scale.min(m.w as f32 / places().1);
    let (w, h) = ((places().1 * k).round() as i32, (TALL * k).round() as i32);
    let atlas = gfx.offscreen(w as u32, h as u32 * 3, k, |p| sample(p, pal)).ok()?;
    Some(Ready(Bar { w, h, k, atlas }, Place { x: m.x, y: m.y, w: m.w, h: m.h }, None, false))
}
impl Ready {
    /// Left, top, width and height of its screen.
    pub fn screen(&self) -> (i32, i32, i32, i32) {
        (self.1.x, self.1.y, self.1.w, self.1.h)
    }
    /// Until somebody is done with it.
    pub fn open(self, w: usize, h: usize, bgra: Vec<u8>) {
        if let Some(c) = Canvas::new(w, h, bgra) {
            let look = || {
                if let Some(l) = &self.2 {
                    l.send(crate::jobs::Msg::Look);
                }
            };
            unsafe { run(c, self.0, self.1, &look, self.3) }
            look();
        }
    }
}
pub fn start(app: &crate::app::App, path: String) {
    let Some(ready) = ready(app) else { return };
    util::thread("draw", move || {
        if let Ok(mut p) = image::load(&path, 0) {
            // On white paper: what is drawn has no transparency.
            for q in p.bgra.as_chunks_mut::<4>().0 {
                let rest = 255 - q[3];
                *q = [q[0].saturating_add(rest), q[1].saturating_add(rest), q[2].saturating_add(rest), 255];
            }
            ready.open(p.w as usize, p.h as usize, p.bgra);
        }
    });
}

/// How the picture lies on the screen: in its own size if there is room, and smaller if not.
fn fit(pic: (usize, usize), screen: (i32, i32)) -> (f32, i32, i32) {
    let k = (screen.0 as f32 / pic.0 as f32).min(screen.1 as f32 / pic.1 as f32).min(1.0);
    let (w, h) = ((pic.0 as f32 * k).round() as i32, (pic.1 as f32 * k).round() as i32);
    (k, (screen.0 - w) / 2, (screen.1 - h) / 2)
}
/// Below the picture, or over its lower edge where there is no room.
fn below(pic_bottom: i32, bar: i32, screen: i32) -> i32 {
    (pic_bottom + 4).min(screen - bar - 4).max(0)
}

fn header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }
}

struct Stage {
    dc: HDC,
    pic: Canvas,
    k: f32,
    x: i32,
    y: i32,
    screen: (i32, i32),
    bar: Bar,
    bar_at: (i32, i32),
    /// The toolbar comes together here, so that it never flickers.
    buffer: HDC,
    atlas: HDC,
}
impl Stage {
    unsafe fn picture(&self, to: HDC, a: Area, off: (i32, i32)) {
        if a.0 >= a.2 || a.1 >= a.3 {
            return;
        }
        // Whole pixels of the screen, and what belongs to them.
        let at = |v: usize| (v as f32 * self.k).floor() as i32;
        let up = |v: usize| (v as f32 * self.k).ceil() as i32;
        let (l, t, r, b) = (at(a.0), at(a.1), up(a.2), up(a.3));
        let rows = &self.pic.view()[a.1 * self.pic.w * 4..a.3 * self.pic.w * 4];
        let info = header(self.pic.w as i32, (a.3 - a.1) as i32);
        unsafe {
            StretchDIBits(to, self.x + l - off.0, self.y + t - off.1, r - l, b - t, a.0 as i32, 0, (a.2 - a.0) as i32, (a.3 - a.1) as i32, rows.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
        }
    }
    fn all(&self) -> Area {
        (0, 0, self.pic.w, self.pic.h)
    }
    unsafe fn show(&self, a: Area) {
        // Next to a smaller copy a pixel depends on its neighbours.
        let more = |v: usize, by: isize, most: usize| v.saturating_add_signed(by).min(most);
        let a = if self.k < 1.0 { (more(a.0, -4, self.pic.w), more(a.1, -4, self.pic.h), more(a.2, 4, self.pic.w), more(a.3, 4, self.pic.h)) } else { a };
        unsafe {
            let kept = SaveDC(self.dc);
            let (x, y) = self.bar_at;
            ExcludeClipRect(self.dc, x, y, x + self.bar.w, y + self.bar.h);
            self.picture(self.dc, a, (0, 0));
            RestoreDC(self.dc, kept);
        }
    }
    unsafe fn tools(&self, state: impl Fn(usize) -> usize) {
        let (w, h) = (self.bar.w, self.bar.h);
        unsafe {
            FillRect(self.buffer, &RECT { left: 0, top: 0, right: w, bottom: h }, BACK.with(|b| b.get()) as HBRUSH);
            self.picture(self.buffer, self.all(), self.bar_at);
            let mix = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
            let part = |x: i32, to: i32, n: usize| {
                AlphaBlend(self.buffer, x, 0, to - x, h, self.atlas, x, h * n as i32, to - x, h, mix);
            };
            // Each button from the row for how it is, and what lies between them from the first.
            let mut x = 0;
            for (i, r) in places().0.into_iter().enumerate() {
                let (l, q) = ((r.x * self.bar.k) as i32, (r.right() * self.bar.k) as i32);
                if l > x {
                    part(x, l, 0);
                }
                part(l.max(x), q, state(i));
                x = q;
            }
            part(x, w, 0);
            BitBlt(self.dc, self.bar_at.0, self.bar_at.1, w, h, self.buffer, 0, 0, SRCCOPY);
        }
    }
    fn hit(&self, x: i32, y: i32) -> Option<Option<usize>> {
        let (x, y) = ((x - self.bar_at.0) as f32 / self.bar.k, (y - self.bar_at.1) as f32 / self.bar.k);
        let (all, w) = places();
        rect(PAD, PAD, w - 2.0 * PAD, 56.0).contains(x, y).then(|| all.iter().position(|r| r.contains(x, y)))
    }
    fn on_picture(&self, x: i32, y: i32) -> (f32, f32) {
        ((x - self.x) as f32 / self.k, (y - self.y) as f32 / self.k)
    }
}
thread_local!(static BACK: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });

/// The folder in which Windows keeps its screenshots, too.
fn save(c: &Canvas) -> Option<std::path::PathBuf> {
    let dir = smooth_platform::apps::screenshots()?;
    std::fs::create_dir_all(&dir).ok()?;
    let t = smooth_core::date::stamp(util::local_now());
    let path = (1..).map(|n| dir.join(if n == 1 { format!("Screenshot {t}.png") } else { format!("Screenshot {t} ({n}).png") })).find(|p| !p.exists())?;
    if image::save_png(&path, &image::Pixels { w: c.w as u32, h: c.h as u32, bgra: c.view().to_vec() }).is_err() {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(path)
}

unsafe fn say(h: HWND, s: &str) {
    let s: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(h, s.as_ptr(), w!("Nova Snipping Tool"), MB_OK | MB_ICONERROR) };
}

unsafe fn run(pic: Canvas, bar: Bar, on: Place, look: &dyn Fn(), own: bool) {
    unsafe {
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("Nova Snipping Tool"), WS_POPUP | 0x100 /* SS_NOTIFY */, on.x, on.y, on.w, on.h, null_mut(), null_mut(), null_mut(), null());
        if hwnd.is_null() {
            return;
        }
        let back = CreateSolidBrush(0x00141414);
        BACK.set(back as isize);
        ShowWindow(hwnd, SW_SHOW);
        smooth_platform::wins::front(hwnd as isize);
        SetFocus(hwnd);
        let before = DRAWING.swap(hwnd as isize, Relaxed);
        look();
        let dc = GetDC(hwnd);
        SetStretchBltMode(dc, HALFTONE);
        let (k, x, y) = fit((pic.w, pic.h), (on.w, on.h));
        let low = y + (pic.h as f32 * k).round() as i32;
        let bar_at = ((on.w - bar.w) / 2, below(low, bar.h, on.h));
        let (buffer, atlas) = (CreateCompatibleDC(dc), CreateCompatibleDC(dc));
        SetStretchBltMode(buffer, HALFTONE);
        let picture = CreateCompatibleBitmap(dc, bar.w, bar.h);
        let mut bits = null_mut();
        let sheet = CreateDIBSection(dc, &header(bar.w, bar.h * 3), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(bar.atlas.as_ptr(), bits.cast::<u8>(), bar.atlas.len().min((bar.w * bar.h * 3 * 4) as usize));
        }
        let old = (SelectObject(buffer, picture), SelectObject(atlas, sheet));
        let mut s = Stage { dc, pic, k, x, y, screen: (on.w, on.h), bar, bar_at, buffer, atlas };

        let (mut tool, mut colour, mut hover, mut drawing) = (0usize, TOOLS, None::<usize>, false);
        let looks = |tool: usize, colour: usize, hover: Option<usize>| move |i: usize| if i == tool || i == colour { 2 } else { usize::from(hover == Some(i)) };
        let everything = |s: &Stage| {
            // Around the picture, never under it: it would be seen for a moment.
            let kept = SaveDC(dc);
            let (r, b) = (s.x + (s.pic.w as f32 * s.k).round() as i32, s.y + (s.pic.h as f32 * s.k).round() as i32);
            ExcludeClipRect(dc, s.x, s.y, r, b);
            ExcludeClipRect(dc, s.bar_at.0, s.bar_at.1, s.bar_at.0 + s.bar.w, s.bar_at.1 + s.bar.h);
            FillRect(dc, &RECT { left: 0, top: 0, right: s.screen.0, bottom: s.screen.1 }, back);
            RestoreDC(dc, kept);
            s.show(s.all());
        };
        everything(&s);
        s.tools(looks(tool, colour, hover));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            // Of a mouse message; it can be outside while something is drawn.
            let (px, py) = ((msg.lParam & 0xFFFF) as i16 as i32, (msg.lParam >> 16 & 0xFFFF) as i16 as i32);
            let mut press = None;
            match msg.message {
                WM_PAINT => {
                    ValidateRect(hwnd, null());
                    everything(&s);
                    s.tools(looks(tool, colour, hover));
                }
                WM_SETCURSOR => {}
                WM_CLOSE => break,
                WM_SYSCOMMAND if msg.wParam & 0xFFF0 == SC_CLOSE as usize => break,
                WM_KEYDOWN => {
                    let ctrl = GetKeyState(VK_CONTROL.into()) < 0;
                    match msg.wParam as u16 {
                        VK_ESCAPE => break,
                        VK_RETURN => press = Some(COPY),
                        VK_Z if ctrl => press = Some(UNDO),
                        VK_C if ctrl => press = Some(COPY),
                        VK_S if ctrl => press = Some(SAVE),
                        n @ VK_1..=VK_5 => press = Some(usize::from(n - VK_1)),
                        _ => {}
                    }
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => match s.hit(px, py) {
                    Some(b) => press = b,
                    None => {
                        let hex = COLOURS[colour - TOOLS].to_le_bytes();
                        let width = (4.0 / s.k * s.bar.k).max(2.0);
                        let a = s.pic.begin(Tool::ALL[tool], [hex[0], hex[1], hex[2]], width, s.on_picture(px, py));
                        drawing = true;
                        SetCapture(hwnd);
                        s.show(a);
                    }
                },
                WM_MOUSEMOVE if drawing => {
                    let a = s.pic.to(s.on_picture(px, py));
                    s.show(a);
                }
                WM_LBUTTONUP if drawing => {
                    s.pic.end();
                    drawing = false;
                    ReleaseCapture();
                    // Something may lie under them now.
                    s.tools(looks(tool, colour, hover));
                }
                WM_MOUSEMOVE => {
                    let over = s.hit(px, py);
                    SetCursor(LoadCursorW(null_mut(), if over.is_some() { IDC_ARROW } else { IDC_CROSS }));
                    if hover != over.flatten() {
                        hover = over.flatten();
                        s.tools(looks(tool, colour, hover));
                    }
                }
                _ => {
                    DispatchMessageW(&msg);
                }
            }
            match press {
                Some(i) if i < TOOLS => tool = i,
                Some(i) if i < UNDO => colour = i,
                Some(UNDO) => {
                    drawing = false;
                    ReleaseCapture();
                    if s.pic.undo() {
                        s.show(s.all());
                    }
                }
                Some(SAVE) => {
                    s.pic.end();
                    if let Some(p) = save(&s.pic) {
                        ShowWindow(hwnd, SW_HIDE);
                        if own { crate::parts::reveal(&p.to_string_lossy()) } else { util::reveal(&p.to_string_lossy()) }
                        break;
                    }
                    say(hwnd, tr("The picture could not be saved."));
                }
                Some(COPY) => {
                    s.pic.end();
                    smooth_platform::keys::mark_snip();
                    if clipboard::write_crop(hwnd as isize, s.pic.view(), s.pic.w * 4, s.pic.w as u32, s.pic.h as u32) {
                        break;
                    }
                    say(hwnd, tr("The picture could not be copied. Please try again."));
                }
                Some(_) => break,
                None => continue,
            }
            s.tools(looks(tool, colour, hover));
        }
        SelectObject(buffer, old.0);
        SelectObject(atlas, old.1);
        DeleteObject(picture);
        DeleteObject(sheet);
        DeleteDC(buffer);
        DeleteDC(atlas);
        ReleaseDC(hwnd, dc);
        let _ = DRAWING.compare_exchange(hwnd as isize, before, Relaxed, Relaxed);
        DestroyWindow(hwnd);
        DeleteObject(back);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_keeps_its_size_where_there_is_room() {
        assert_eq!(fit((800, 600), (1920, 1080)), (1.0, 560, 240));
        assert_eq!(fit((1920, 1080), (1920, 1080)), (1.0, 0, 0));
        assert_eq!(fit((3840, 1080), (1920, 1080)), (0.5, 0, 270));
    }
    #[test]
    fn the_tools_stay_on_the_screen() {
        assert_eq!(below(840, 76, 1080), 844);
        assert_eq!(below(1080, 76, 1080), 1000);
        let (all, w) = places();
        assert!(all.windows(2).all(|p| p[0].right() <= p[1].x) && all[COUNT - 1].right() < w);
    }
}
