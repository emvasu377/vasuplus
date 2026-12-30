// Compact HUD++ pages. Keep CustomLock's drag canvas, menus and scroll handlers.
function vtr(a, b) { return __VASU_RU__ ? a : b; }
function vasuOff(c) {
    c.stats.on = false; c.strafe.on = false; c.zip.on = false; c.hud.on = true;
    c.ex = Object.assign({}, c.ex, { keys: false, split: false, end: false });
    return c;
}
function hudText(parent, label, size, colour, css) {
    var text = txt(parent, label, Object.assign({ fontSize: size + "px", fontFamily: "sans", fontWeight: "bold",
        color: colour, verticalAlign: "center" }, css || {}));
    text.hittest = false;
    return text;
}
function hudButton(parent, id, label, width, fn, selected) {
    var rest = selected ? "#FFEFD73D" : "#FFEFD71A";
    var b = S($.CreatePanel("Button", parent, id), { width: width + "px", height: "32px", marginLeft: "4px",
        borderRadius: "4px", backgroundColor: rest, verticalAlign: "center" });
    b._lab = hudText(b, label, 15, selected ? "#FFEFD7" : "#FFEFD7DD", { horizontalAlign: "center", whiteSpace: "nowrap" });
    b.SetPanelEvent("onmouseover", function () { b.style.backgroundColor = "#FFEFD745"; sfx("hover"); });
    b.SetPanelEvent("onmouseout", function () { b.style.backgroundColor = rest; });
    onClick(b, function () { sfx("click"); fn(); });
    return b;
}
function hudSection(p, title, first, desc) {
    p._card = null;
    var r = box(p, { width: "100%", flowChildren: "down", marginTop: first ? "9px" : "13px", marginBottom: "5px", padding: "0px 6px" });
    if (rowSink) { rowSec = plain(title); rowSink.push({ p:r, t:rowSec, d:plain(desc), s:rowSec, sec:true }); }
    hudText(r, title, 14, "#FFEFD7C4", { letterSpacing: "1.6px", textTransform: "uppercase" });
    if (desc) hudText(r, desc, 14, "#FFEFD7B8", { fontWeight:"normal", marginTop:"3px", width:"100%" });
    return r;
}
function hudRow(p, title, desc) {
    p._card = null;
    var r = box(p, { width:"100%", minHeight:"42px", flowChildren:"right", padding:"5px 10px 5px 12px",
        backgroundColor:"#39362F", borderRadius:"5px", marginBottom:"4px" });
    if (rowSink) rowSink.push({ p:r, t:plain(title), d:plain(desc), s:rowSec });
    var left = box(r, { width:"fill-parent-flow(1)", flowChildren:"down", verticalAlign:"center", marginRight:"10px" });
    hudText(left, title, 17, "#FFEFD7E6", { width:"100%" });
    // Descriptions are available by pointing at a row. Essential instructions stay in section headings.
    if (desc && typeof desc === "string") {
        left.SetPanelEvent("onmouseover", function () { if (pg.f && valid(pg.f.help)) pg.f.help.text = desc; });
        left.SetPanelEvent("onmouseout", function () { if (pg.f && valid(pg.f.help)) pg.f.help.text = ""; });
    }
    return box(r, { flowChildren:"right", verticalAlign:"center", horizontalAlign:"right" });
}
function hudReopen() {
    var mk = scrollMark();
    saveSoon();
    $.Schedule(0.04, function () {
        if (!winOpen() || !valid(ed.panel) || !tab) return;
        openPanel(tab, true); scrollBack(mk);
    });
}
function hudZoom(delta) {
    var next = delta === 0 ? 100 : Math.max(100, Math.min(150, Math.round(menuK() * 100) + delta));
    if (next === cfg.ui.menuSize) return;
    cfg.ui.menuSize = next; hudReopen();
}
function hudLanguage(lang) { if (vSetLang(lang)) { closeMenu(); hudReopen(); } }
function hudReset(fn) { if (pg.f) pg.f.reset = fn; }
function buildTop() {
    var bar = ed.top = box(win, { horizontalAlign:"center", marginTop:"96px", flowChildren:"right", padding:"8px 10px",
        backgroundColor:"#0B0B09F5", borderRadius:"8px", border:"1px solid #FFEFD733" }, "cl_topbar");
    hudText(bar, vtr("Тяни мышью. Клик открывает размер и цвет.", "Drag to move. Click for size and colour."), 15, "#FFEFD7DD", { margin:"0px 10px" });
    hudButton(bar, "cl_menu", vtr("Меню", "Menu"), 82, function () { openPanel(cfg.ui.lastTab || "vhud"); });
    hudButton(bar, "cl_undo", vtr("Отменить", "Undo"), 104, undo);
    hudButton(bar, "cl_done", vtr("Готово", "Done"), 86, closeWin, true);
    topSync();
}
function topSync() {
    if (valid(ed.top)) ed.top.style.visibility = valid(ed.panel) ? "collapse" : "visible";
    Object.keys(ed.topBtns).forEach(function (id) {
        var t = ed.topBtns[id], on = id === tab;
        if (!valid(t.l)) return;
        t.l.style.color = on ? "#FFEFD7" : "#FFEFD7C4";
        t.b.style.borderBottom = "2px solid " + (on ? "#5FE69E" : "#00000000");
    });
    if (pg.f && valid(pg.f.clear)) {
        pg.f.clear.style.visibility = pg.f.reset ? "visible" : "collapse";
        pg.f.clear._lab.text = vtr("СБРОСИТЬ ", "RESET ") + (ed.topBtns[tab] ? ed.topBtns[tab].l.text.toUpperCase() : "HUD");
    }
}
function hudBounds(view, pos, zoom) {
    var k = Math.min(zoom, (view.W-24)/PG_W, (view.H-24)/354);
    var ph = Math.floor(Math.min(812, (view.H - 32) / k));
    var px = Math.max(8, Math.min(view.W-PG_W*k-8, pos ? pos.x : 24));
    var py = Math.max(8, Math.min(view.H-ph*k-8, pos ? pos.y : 44));
    return { x:Math.floor(px), y:Math.floor(py), k:k, h:ph };
}
function buildFrame(full) {
    var old = valid(ed.panel) ? ed.panel : null;
    pgDrop();
    var dim = hudBounds(scr(), ed.panelPos, menuK());
    ed.panelPos = { x:dim.x, y:dim.y };
    var p = ed.panel = box(win, { width: PG_W + "px", height: dim.h + "px", position: dim.x + "px " + dim.y + "px 0px",
        backgroundColor:"#0B0B09F2", border:"1px solid #FFEFD733", borderRadius:"8px", boxShadow:"#000000AA 0px 12px 40px 0px", flowChildren:"down" }, "cl_panel");
    S(p, kCss(dim.k));
    p.SetPanelEvent("onmousedown", function () {
        var ob = overTypeBox(); if (ob) { giveKeys(ob); return; }
        startDrag({ kind:"panel", foc:focusedBox() });
    });
    p.SetPanelEvent("onmouseup", function () { endDrag(); });
    p.SetPanelEvent("onactivate", function () {});
    var hd = box(p, { width:"100%", flowChildren:"right", padding:"12px 12px 10px 20px", borderBottom:"1px solid #FFEFD728" });
    hudText(hd, "VASU+", 34, "#FFEFD7", { fontFamily:"block", letterSpacing:"3px" });
    var credit = box(hd, { width:"fill-parent-flow(1)", flowChildren:"down", verticalAlign:"center", marginLeft:"16px" });
    hudText(credit, "HUD++   jcStani · HoppCX", 12, "#FFEFD7C4");
    hudText(credit, "CustomLock   0ranges_", 12, "#FFEFD7C4");
    hudButton(hd, "vasu_smaller", "−", 32, function () { hudZoom(-10); });
    hudButton(hd, "vasu_restoreSize", Math.round(menuK()*100) + "%", 62, function () { hudZoom(0); }, menuK() !== 1);
    hudButton(hd, "vasu_larger", "+", 32, function () { hudZoom(10); });
    box(hd, { width:"12px", height:"1px" });
    hudButton(hd, "vasu_ru", "RU", 38, function () { hudLanguage("ru"); }, vtr(true,false));
    hudButton(hd, "vasu_en", "EN", 38, function () { hudLanguage("en"); }, vtr(false,true));
    hudButton(hd, "cl_page_close", "×", 32, closeWin)._lab.style.fontSize = "23px";
    var tabs = box(p, { width:"100%", flowChildren:"right", padding:"0px 10px", borderBottom:"1px solid #FFEFD728" });
    ed.topBtns = {};
    var weights = [52, 69, 72, 95, 72, 56, 85, 108, 103];
    TABS.forEach(function (x, i) {
        var b = S($.CreatePanel("Button", tabs, "cl_tab_" + x[0]), { width:weights[i] + "px", height:"38px", borderBottom:"2px solid #00000000" });
        var l = hudText(b, esc(x[1]), 14, "#FFEFD7C4", { horizontalAlign:"center", textTransform:"uppercase", textOverflow:"shrink", whiteSpace:"nowrap" });
        b.SetPanelEvent("onmouseover", function () { b.style.backgroundColor = "#FFEFD710"; sfx("hover"); });
        b.SetPanelEvent("onmouseout", function () { b.style.backgroundColor = "#00000000"; });
        onClick(b, function () { sfx("click"); if (tab !== x[0]) openPanel(x[0]); });
        ed.topBtns[x[0]] = { l:l, b:b };
    });
    var view = box(p, { width:"100%", height:"fill-parent-flow(1)" });
    var f = pg.f = { view:view, line:box(view, { width:"100%", height:"1px", backgroundColor:"#FFEFD728", visibility:"collapse", zIndex:"5" }), lit:"0" };
    f.line.hittest = false; pvBox = null;
    var foot = box(p, { width:"100%", padding:"10px 14px", flowChildren:"right", borderTop:"1px solid #FFEFD728" });
    var move = hudButton(foot, "cl_move", vtr("ДВИГАТЬ ЭЛЕМЕНТЫ", "MOVE ELEMENTS"), 202, closePanel);
    move._lab.style.color = "#5FE69E";
    f.help = hudText(foot, "", 13, "#FFEFD7CC", { width:"fill-parent-flow(1)", margin:"0px 8px", height:"36px", textOverflow:"ellipsis", fontWeight:"normal" });
    f.clear = hudButton(foot, "vasu_page_reset", "", 238, function () { if (f.reset) f.reset(); });
    f.clear.style.border = "1px solid #FFEFD755";
    body = pgScroller(); pg.c = pgDraw(body); gs.y = gs.to = 0; gs.on = false;
    if (!gs.run && !gs.bad && editing) { gs.run = true; $.Schedule(0.0, gsTick); }
    reveal(p, full ? 0 : 1, function () { if (old && valid(old)) old.DeleteAsync(0); pg.up = true; pgShown(); });
    if (fontOf("menus")) tickFonts(true);
    topSync();
}
