#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::glyph;
use windows_sys::Win32::{UI::Input::KeyboardAndMouse::{GetFocus}};

// ---------- painting ----------

/// GDI+ for anti-aliased rounded shapes (started once in main); fill() falls back to plain GDI without it.
pub fn gdiplus_start() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    unsafe {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, ptr::null_mut());
    }
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
pub(crate) unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    fill_flat(dc, r, c, rad);
    winrust_common::style::finish(dc, r, c, rad);
}

/// Fast flat rectangle fill using the stock DC_BRUSH (no CreateSolidBrush / DeleteObject churn).
pub(crate) unsafe fn fill_rect_solid(dc: HDC, r: &RECT, c: u32) {
    let prev = SetDCBrushColor(dc, c);
    FillRect(dc, r, GetStockObject(DC_BRUSH) as HBRUSH);
    SetDCBrushColor(dc, prev);
}

/// `fill` for what lies next to plain areas and edit boxes: over glass the colours of GDI+ cover it, while those of GDI,
/// which these are painted with, shine on it.
pub(crate) unsafe fn fill_clear(dc: HDC, r: RECT, c: u32, rad: i32) {
    let rad = if winrust_common::style::style().square() { 0 } else { rad };
    // A region counts from the corner of the bitmap, and the list paints a single row into one that begins at that row.
    let mut at = r;
    LPtoDP(dc, &mut at as *mut RECT as *mut POINT, 2);
    let shape = CreateRoundRectRgn(at.left, at.top, at.right + 1, at.bottom + 1, rad, rad);
    let kept = SaveDC(dc);
    ExtSelectClipRgn(dc, shape, RGN_AND);
    fill_rect_solid(dc, &r, c);
    RestoreDC(dc, kept);
    DeleteObject(shape);
}

unsafe fn fill_flat(dc: HDC, r: RECT, c: u32, rad: i32) {
    let rad = if winrust_common::style::style().square() { 0 } else { rad };
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if wd <= 0.0 || ht <= 0.0 { return; }
    if rad <= 0 {
        fill_rect_solid(dc, &r, c);
        return;
    }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let prev = SetDCBrushColor(dc, c);
        let (ob, op) = (SelectObject(dc, GetStockObject(DC_BRUSH)), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        SetDCBrushColor(dc, prev);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // pixel i spans [i, i+1): straight edges stay crisp
    let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(wd).min(ht));
    let mut path: *mut GpPath = ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let argb = 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255); // COLORREF -> ARGB
    struct SolidBr(Cell<*mut GpSolidFill>);
    impl Drop for SolidBr { fn drop(&mut self) { let p = self.0.get(); if !p.is_null() { unsafe { GdipDeleteBrush(p as *mut GpBrush); } } } }
    thread_local! { static SOLID_BR: SolidBr = const { SolidBr(Cell::new(ptr::null_mut())) }; }
    let mut br = SOLID_BR.with(|b| b.0.get());
    if br.is_null() {
        if GdipCreateSolidFill(argb, &mut br) == 0 && !br.is_null() { SOLID_BR.with(|b| b.0.set(br)); }
    } else {
        GdipSetSolidFillColor(br, argb);
    }
    if !br.is_null() { GdipFillPath(g, br as *mut GpBrush, path); }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

/// What the first letter leaves free before it and the last one after it, in the font of `dc`. Room round a text is even
/// only when it is counted from the letters themselves.
pub(crate) unsafe fn bearings(dc: HDC, text: &[u16]) -> (i32, i32) {
    let of = |c: Option<&u16>| {
        let mut abc: ABC = std::mem::zeroed();
        match c {
            Some(&c) if c != 32 && GetCharABCWidthsW(dc, c as u32, c as u32, &mut abc) != 0 => (abc.abcA.clamp(-sc(3), sc(3)), abc.abcC.clamp(-sc(3), sc(3))),
            _ => (0, 0),
        }
    };
    (of(text.first()).0, of(text.last()).1)
}

pub(crate) unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    if flags & DT_CENTER != 0 && glyph::centred(dc, s, r, c) { return; }
    SetTextColor(dc, c);
    thread_local! { static WIDE: RefCell<Vec<u16>> = RefCell::new(Vec::with_capacity(128)); }
    WIDE.with_borrow_mut(|buf| {
        buf.clear();
        buf.extend(s.encode_utf16());
        DrawTextW(dc, buf.as_ptr(), buf.len() as i32, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    });
}

/// The colour of an error: a red that reads on a light and on a dark window.
pub(crate) fn error_red() -> u32 { mix(winrust_common::style::rgb(224, 48, 48), pal().text, 0.25) }

/// A brush for what Windows paints with it: on glass it has the veil in it.
pub(crate) unsafe fn veiled_brush(c: u32) -> HBRUSH {
    let much = winrust_common::backbuf::veil();
    if much == 0 { return CreateSolidBrush(c); }
    let mut px = [(c & 255) << 16 | c & 0xFF00 | c >> 16 & 255; 64];
    winrust_common::backbuf::veiled(&mut px, much);
    let bmp = CreateBitmap(8, 8, 1, 32, px.as_ptr().cast());
    let b = CreatePatternBrush(bmp);
    DeleteObject(bmp);
    b
}
/// The one for the box one types in, which paints itself.
pub(crate) unsafe fn box_brush() -> isize {
    if BRUSH.get() == 0 { BRUSH.set(veiled_brush(pill()) as isize); }
    BRUSH.get()
}

/// A rounded highlight that eases in on hover and flashes in the accent colour on click; `base` is what it sits on.
pub(crate) unsafe fn glow(dc: HDC, key: i32, r: RECT, base: u32, to: u32, rad: i32, on: bool) {
    let (t, p) = (hv(key, on), press_t(key));
    if t > 0.01 || p > 0.0 { fill_clear(dc, r, mix(mix(base, to, t), pal().accent, 0.45 * p), 2 * rad); }
}

/// Draws nothing outside of `r`.
unsafe fn clipped(dc: HDC, r: RECT, draw: impl FnOnce()) {
    let kept = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    draw();
    RestoreDC(dc, kept);
}

/// A folder's colour label, 8 px round.
pub(crate) unsafe fn spot(dc: HDC, cx: i32, cy: i32, c: u32) {
    fill(dc, rc(cx - sc(4), cy - sc(4), cx + sc(4), cy + sc(4)), c, sc(8));
}

pub(crate) unsafe fn paint_chrome(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    // everything painting needs from the window state, copied out so nothing is borrowed while drawing
    let snap = ST.with(|c| c.try_borrow().ok().map(|s| (s.tabs.iter().map(|t| label(&t.dir)).collect::<Vec<_>>(), s.active, s.hist.pos > 0 || searching() && !recent(), s.hist.pos + 1 < s.hist.v.len(), s.thumbs, s.edit, s.dir.clone(), s.tabs.iter().map(|t| labels::color(&t.dir)).collect::<Vec<_>>(), s.tabs.iter().map(|t| if home::is(&t.dir) { "\u{E80F}" } else if this_pc(&t.dir) { "\u{E7F4}" } else { "\u{E8B7}" }).collect::<Vec<_>>())));
    let Some((labels, active, can_back, can_fwd, thumbs, edit, dir, colors, signs)) = snap else { EndPaint(hwnd, &ps); return };
    thread_local!(static FRAME: winrust_common::backbuf::BackBuffer = const { winrust_common::backbuf::BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(hwnd, &ps); return; }
    BUSY.set(false);
    fill_rect_solid(dc, &cr, pal().bg);
    winrust_common::style::backdrop(dc, cr, sc(100) as f32 / 100.0);
    SetBkMode(dc, TRANSPARENT as i32);
    let l = layout(cr.right, labels.len());
    let hot = HOT.get();
    let f_chev = kept_font(9, 400, winrust_common::style::icon_face()) as HFONT;
    let (f_txt, f_glyph, f_small, f_chip) = (kept_font(13, 400, ui_face()) as HFONT, kept_font(16, 400, winrust_common::style::icon_face()) as HFONT, kept_font(12, 400, winrust_common::style::icon_face()) as HFONT, kept_font(12, 400, ui_face()) as HFONT);
    let of = SelectObject(dc, f_txt);

    fill_rect_solid(dc, &rc(0, sc(TAB_ROW), cr.right, cr.bottom), bar());

    // tabs
    let drag = TABDRAG.get().filter(|d| d.moved);
    let (shown, gone, plus_x) = MOVES.with_borrow_mut(|m| m.step(cr.right, &l.tabs, &labels, l.plus.left));
    if MOVES.with_borrow(|m| m.on) { BUSY.set(true); }
    for (r, much, name) in &gone {
        let base = mix(pal().bg, pal().hover, *much);
        fill(dc, *r, base, sc(8));
        clipped(dc, *r, || text(dc, name, rc(r.left + sc(14), r.top, r.left + sc(220), r.bottom), mix(base, pal().dim, *much), DT_LEFT));
    }
    for (i, (t, whole)) in shown.iter().zip(&l.tabs).enumerate() {
        if t.right <= t.left { continue; }
        let on = i == active;
        let (th, ta) = (hv(TAB + i as i32, hot == TAB + i as i32 || hot == CLOSE + i as i32), hv(TAB_ACTIVE + i as i32, on));
        let p = press_t(TAB + i as i32);
        let base = mix(mix(mix(pal().bg, bar(), 0.6 * th), bar(), ta), pal().accent, 0.35 * p);
        // the chosen one is one piece with what is below it
        let (picked, pulled) = drag.map_or((false, false), |d| (d.from == i, d.from == i && d.outside && (l.tabs.len() > 1 || !d.target.is_null())));
        // the dragged tab is dimmed in its old place (or lit while it is being pulled out into a new window)
        let c = if pulled { mix(base, pal().accent, 0.45) } else if picked { mix(base, pal().bg, 0.55) } else { base };
        let low = if on { t.bottom + sc(12) } else { t.bottom - sc(4) };
        if c != pal().bg { clipped(dc, *t, || fill_clear(dc, rc(t.left, t.top, t.right, low), c, sc(16))); }
        SelectObject(dc, f_txt);
        // what is in it keeps its size while the tab opens
        let whole = rc(t.left, t.top, t.left + whole.right - whole.left, t.bottom);
        let by = whole.left - l.tabs[i].left;
        let close = if labels.len() > 1 && l.close[i].right > 0 { rc(l.close[i].left + by, l.close[i].top, l.close[i].right + by, l.close[i].bottom) } else { rc(0, 0, 0, 0) };
        let (mut text_r, has_spot) = tab_caption(whole, close, colors[i].is_some());
        if has_spot { if let Some(c) = colors[i] { spot(dc, t.left + sc(16), (t.top + t.bottom) / 2, c); } }
        if !has_spot && text_r.right - text_r.left > sc(56) {
            SelectObject(dc, f_small);
            let sign = signs[i];
            clipped(dc, *t, || text(dc, sign, rc(t.left + sc(12), t.top, t.left + sc(28), t.bottom), mix(pal().dim, pal().text, ta.max(th)), DT_CENTER));
            text_r.left = t.left + sc(34);
            SelectObject(dc, f_txt);
        }
        if text_r.right > text_r.left { clipped(dc, *t, || text(dc, &labels[i], text_r, mix(pal().dim, pal().text, ta.max(th)), DT_LEFT)); }
        if close.right > 0 && close.right <= t.right && (on || th > 0.05) {
            let c = close;
            SelectObject(dc, f_small);
            let c = glyph::fit(dc, "\u{E711}", c);
            glow(dc, CLOSE + i as i32, c, base, lift(), sc(8), hot == CLOSE + i as i32);
            text(dc, "\u{E711}", c, mix(pal().dim, pal().text, if hot == CLOSE + i as i32 { 1.0 } else { 0.4 }), DT_CENTER);
        }
    }
    // where a dragged tab would land: the halo in that gap (also while a tab from another explorer is over this window),
    // and a ghost of a locally dragged tab following the pointer
    let local = drag.filter(|d| !d.outside && l.tabs.len() > 1);
    if let Some(slot) = local.map(|d| d.slot).or(REMOTE_HOVER.get()) {
        let gx = tab_gap_x(&l.tabs, slot, sc(12), sc(2));
        fill(dc, rc(gx - sc(5), sc(12), gx + sc(5), sc(32)), mix(pal().bg, pal().accent, 0.28), sc(5));
    }
    if let Some(d) = local {
        if let (Some(from_t), Some(from_label)) = (l.tabs.get(d.from), labels.get(d.from)) {
            let gw = (from_t.right - from_t.left).clamp(sc(76), sc(180));
            let gl = (d.x - gw / 2).clamp(sc(8), (cr.right - sc(8) - gw).max(sc(8)));
            let g = rc(gl, sc(11), gl + gw, sc(33));
            fill(dc, g, pal().accent, sc(8));
            fill(dc, rc(g.left + 1, g.top + 1, g.right - 1, g.bottom - 1), mix(pal().active, pal().accent, 0.10), sc(7));
            SelectObject(dc, f_txt);
            text(dc, from_label, rc(g.left + sc(10), g.top, g.right - sc(10), g.bottom), pal().text, DT_LEFT);
        }
    }
    SelectObject(dc, f_small);
    for (k, r, g, enabled) in [(TABS_PREV, l.tabs_prev, "\u{E76B}", l.can_prev()), (TABS_NEXT, l.tabs_next, "\u{E76C}", l.can_next())] {
        if r.right <= r.left { continue; }
        let r = glyph::fit(dc, g, r);
        if enabled { glow(dc, k, r, pal().bg, pal().hover, sc(6), hot == k); }
        text(dc, g, r, if enabled { mix(pal().dim, pal().text, if hot == k { 1.0 } else { 0.4 }) } else { off() }, DT_CENTER);
    }
    if l.plus.right > l.plus.left {
        let r = glyph::fit(dc, "\u{E710}", rc(plus_x, l.plus.top, plus_x + l.plus.right - l.plus.left, l.plus.bottom));
        // no flash of the accent colour: the new tab answers the click
        let lit = hv(PLUS, hot == PLUS);
        if lit > 0.01 { fill(dc, r, mix(pal().bg, pal().hover, lit), sc(6)); }
        text(dc, "\u{E710}", r, pal().dim, DT_CENTER);
    }

    // toolbar buttons
    SelectObject(dc, f_glyph);
    for (k, r, g, enabled) in [(BACK, l.back, "\u{E72B}", can_back), (FWD, l.fwd, "\u{E72A}", can_fwd), (UP, l.up, "\u{E74A}", crate::up_target(&dir).is_some()), (RELOAD, l.reload, "\u{E72C}", true), (MORE, l.more, "\u{E712}", true)] {
        if r.right <= r.left { continue; }
        let r = glyph::fit(dc, g, r);
        if enabled { glow(dc, k, r, bar(), lift(), sc(8), hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }
    // those with words on them; Details is lit while its pane is shown
    let side_on = crate::details::enabled();
    for (k, r, g) in [(NEW, l.new, "\u{E710}"), (SORT, l.sort, "\u{E8CB}"), (VIEW, l.view, if thumbs { "\u{E80A}" } else { "\u{E8FD}" }), (SIDE, l.side, "\u{E8A0}")] {
        if r.right <= r.left { continue; }
        let words = r.right - r.left > sc(36);
        let r = if words { r } else { glyph::fit(dc, g, r) };
        let base = if k == SIDE && side_on { lift() } else { bar() };
        if base != bar() { fill_clear(dc, r, base, sc(16)); }
        glow(dc, k, r, base, lift(), sc(8), hot == k);
        SelectObject(dc, f_glyph);
        if !words {
            text(dc, g, r, pal().text, DT_CENTER);
            continue;
        }
        text(dc, g, rc(r.left + sc(10), r.top, r.left + sc(26), r.bottom), pal().text, DT_CENTER);
        SelectObject(dc, f_txt);
        text(dc, button_label(k), rc(r.left + sc(34), r.top, r.right - sc(if k == SIDE { 6 } else { 22 }), r.bottom), pal().text, DT_LEFT);
        if k != SIDE {
            SelectObject(dc, f_chev);
            text(dc, "\u{E70D}", rc(r.right - sc(22), r.top, r.right - sc(8), r.bottom), pal().dim, DT_CENTER);
        }
    }
    SelectObject(dc, f_glyph);
    // thin lines between the groups
    for (a, b) in [(l.new, l.cmds.first()), (l.cmds.last().copied().unwrap_or(l.new), Some(&l.sort))] {
        let Some(b) = b.filter(|b| a.right > a.left && b.right > b.left) else { continue };
        let x = (a.right + b.left) / 2;
        fill_rect_solid(dc, &rc(x, a.top + sc(10), x + 1, a.bottom - sc(10)), mix(bar(), pal().text, 0.14));
    }
    // what is for files is faint while none is chosen; Paste is not for files
    let (picked, here) = (CHOSEN.get(), !crate::no_folder(&dir));
    for (k, r, g) in l.cmds.iter().enumerate().map(|(i, r)| (CMD + i as i32, *r, CMD_GLYPHS[i])).chain([(SHARE, l.share, "\u{E72D}")]) {
        if r.right <= r.left { continue; }
        let on = if k == CMD + 2 { here } else { picked };
        let r = glyph::fit(dc, g, r);
        if on { glow(dc, k, r, bar(), lift(), sc(8), hot == k); }
        text(dc, g, r, if on { pal().text } else { off() }, DT_CENTER);
    }

    // address pill: a line round it only while it is being edited
    let own_box = in_search_box(&l);
    let typing = !edit.is_null() && GetFocus() == edit;
    let focused = typing && !own_box;
    let f = hv(2000, focused);
    let edged = |r: RECT, f: f32| {
        if f > 0.01 { fill(dc, r, mix(pill(), pal().accent, f), sc(12)); }
        fill_clear(dc, rc(r.left + 1, r.top + 1, r.right - 1, r.bottom - 1), pill(), sc(11)); // like the edit box on it
    };
    edged(l.pill, f);
    SelectObject(dc, f_glyph);
    let searching = SEARCHING.with_borrow(|s| s.clone());
    text(dc, if recent() && !asking() { "\u{E80F}" } else if searching.is_some() || asking() && !own_box { "\u{E721}" } else if this_pc(&dir) { "\u{E7F4}" } else { "\u{E838}" }, rc(l.pill.left + sc(10), l.pill.top, l.pill.left + sc(38), l.pill.bottom), mix(pal().dim, pal().accent, f), DT_CENTER);
    let sr = if let Some((chip_label, chip_w)) = scope_chip_metrics(hwnd, &dir) {
        let sr = rc((l.pill.right - sc(6) - chip_w).max(l.pill.left + sc(44)), l.pill.top + sc(5), l.pill.right - sc(6), l.pill.bottom - sc(5));
        SCOPE_RECT.set(sr);
        let chip_base = mix(pill(), pal().text, 0.08);
        fill(dc, sr, chip_base, sc(8));
        glow(dc, SCOPE, sr, chip_base, pal().hover, sc(8), hot == SCOPE);
        SelectObject(dc, f_chip);
        text(dc, &chip_label, sr, if hot == SCOPE { pal().text } else { pal().accent }, DT_CENTER);
        sr
    } else {
        let empty = rc(0, 0, 0, 0);
        SCOPE_RECT.set(empty);
        empty
    };
    // not being edited: the path as clickable parts, like Windows 11 Explorer ("C: > Users > me"); the edit box is hidden
    let mut crumbs = vec![];
    if !focused {
        let (x0, x1) = (l.pill.left + sc(40), if sr.right > sr.left { sr.left - sc(8) } else { l.pill.right - sc(12) });
        let (t, b) = (l.pill.top + sc(5), l.pill.bottom - sc(5));
        if let Some(q) = &searching {
            SelectObject(dc, f_txt);
            text(dc, &if recent() { home::title().to_string() } else { tf!("Результаты для «{q}»", "Results for \u{201C}{q}\u{201D}", ar: "نتائج “{q}”", ja: "「{q}」の検索結果", pt: "Resultados para \u{201C}{q}\u{201D}", zh: "“{q}”的搜索结果", es: "Resultados de «{q}»", de: "Ergebnisse für „{q}“", fr: "Résultats pour « {q} »", tr: "\u{201C}{q}\u{201D} için sonuçlar", tw: "「{q}」的搜尋結果", uk: "Результати для «{q}»", pl: "Wyniki dla „{q}”") }, rc(x0 + sc(6), l.pill.top, x1.max(x0 + sc(6)), l.pill.bottom), pal().accent, DT_LEFT);
        } else {
            let parts = crumbs_of(&dir);
            let width = |s: &str| { let mut r = rc(0, 0, 0, 0); DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX); let (a, c) = bearings(dc, &s.encode_utf16().collect::<Vec<_>>()); r.right - a - c + 2 * sc(8) };
            let chev = sc(18);
            SelectObject(dc, f_txt);
            let ws: Vec<i32> = parts.iter().map(|p| width(&p.0)).collect();
            // too long: drop parts from the left; a "..." part then opens the last one dropped
            let mut first = 0;
            while first + 1 < parts.len() && ws[first..].iter().sum::<i32>() + chev * (parts.len() - first) as i32 + width("\u{2026}") > x1 - x0 { first += 1; }
            let mut shown: Vec<(String, PathBuf, i32)> = vec![];
            if first > 0 { shown.push(("\u{2026}".into(), parts[first - 1].1.clone(), width("\u{2026}"))); }
            shown.extend(parts[first..].iter().zip(&ws[first..]).map(|(p, &wd)| (p.0.clone(), p.1.clone(), wd)));
            let mut x = x0;
            let last = shown.len().saturating_sub(1);
            for (i, (label, path, wd)) in shown.into_iter().enumerate() {
                let r = rc(x, t, (x + wd).min(x1), b);
                glow(dc, CRUMB + i as i32, r, pill(), pal().hover, sc(8), hot == CRUMB + i as i32);
                SelectObject(dc, f_txt);
                let a = bearings(dc, &label.encode_utf16().collect::<Vec<_>>()).0;
                let to = if x + wd > x1 { r.right - sc(8) } else { r.right };
                text(dc, &label, rc(r.left + sc(8) - a, r.top, to, r.bottom), if i == last { pal().text } else { mix(pal().dim, pal().text, if hot == CRUMB + i as i32 { 1.0 } else { 0.35 }) }, DT_LEFT);
                crumbs.push((r, path));
                x = r.right;
                if i < last {
                    SelectObject(dc, f_small);
                    text(dc, "\u{E76C}", rc(x, t, x + chev, b), mix(pal().dim, pill(), 0.3), DT_CENTER);
                    x += chev;
                }
            }
        }
    }
    CRUMBS.set(crumbs);

    // the search box, or in a narrow window only its sign
    if l.search.right - l.search.left > sc(36) {
        let f = hv(2001, typing && own_box);
        edged(l.search, f.max(0.25 * hv(SEARCH, hot == SEARCH)));
        SelectObject(dc, f_small);
        text(dc, "\u{E721}", rc(l.search.right - sc(32), l.search.top, l.search.right - sc(10), l.search.bottom), mix(pal().dim, pal().text, f), DT_CENTER);
        if !(typing && own_box) {
            SelectObject(dc, f_txt);
            let r = rc(l.search.left + sc(12), l.search.top, l.search.right - sc(38), l.search.bottom);
            match search_query().filter(|_| !recent()) {
                Some(q) => text(dc, &q, r, pal().text, DT_LEFT),
                None => text(dc, &tf!("Поиск: {}", "Search {}", if recent() { pc_label().to_string() } else { crate::label(&dir) }), r, pal().dim, DT_LEFT),
            }
        }
    } else {
        SelectObject(dc, f_glyph);
        let r = glyph::fit(dc, "\u{E721}", l.search);
        glow(dc, SEARCH, r, bar(), lift(), sc(8), hot == SEARCH);
        text(dc, "\u{E721}", r, pal().text, DT_CENTER);
    }

    FRAME.with(|f| f.show(wdc, &cr));
    SelectObject(dc, of);
    if BUSY.get() { winrust_common::frames::next(hwnd, 4); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}
