//! Prune unreachable upstream features after localization, before serializing Panorama.
//! Anchors deliberately fail the build on source drift. The original mod archive stays intact.
use super::{edit, swap, R};

const RUNTIME: &str = include_str!("cl_runtime.js");

pub(super) fn patch(s: &mut String) -> R<()> {
    // HUD and dashboard both load this file. The HUD is also present in the
    // Hideout and owns Esc, party lane, storage, music and language selection.
    edit(s, "IN_HUD = !!HUD_P;", "IN_HUD = !!HUD_P;\n    if (!IN_HUD) return;")?;
    // Retain the old save format, but never schedule its objectives, panels or alarms.
    swap(s, "sched: /*@SCHED@*/[", "tabMap: { on:", "sched: [],\n        ")?;
    edit(s, "timers: true, pos:", "timers: false, pos:")?;
    edit(s, "powerupTimer: true, playButton:", "powerupTimer: false, playButton:")?;
    edit(s, "c.stats.on = false;", "c.timers = c.powerupTimer = false; c.sched = []; c.stats.on = false;")?;
    edit(s, r#"groups: [{ ids: ["powerups", "timers"], dir: "down" }]"#, "groups: []")?;
    swap(s, "var TIMER_ICONS = {", "function wShadow(", "var clockNow = null;\n    ")?;
    swap(s, "function board() {", "var HEAL_SPOTS =", "")?;
    swap(s, "var RIM_MAX =", "function tagLive()", "")?;
    swap(s, "var RIM_PICKS =", "function mapLeft(", "")?;
    swap(s, "function tickRim(root)", "function tagOn()", "")?;
    swap(s, "try { tickRim(root);", "try { tickTag(root);", "")?;
    swap(s, "Object.keys(rim.b).forEach(", "if (mtag.r && valid(mtag.r.root))", "")?;
    edit(s, "board() ? 1 : 0, ", "")?;
    edit(s, "hosts = {}; ws = {}; tiles = {};", "hosts = {}; ws = {};")?;

    // No hidden stats collector, frame counter, zipline ring, key overlay,
    // strafe trainer, match recap, or soul splits in the VASU+ tab set.
    for (start, end) in [
        ("var STATS = [[", "var CV_VAL ="),
        ("function statOn(id)", "var ITEM_ICONS ="),
        ("var SF_X0 =", "var ult = { list:"),
        ("var XKEYS =", "function xDead()"),
        ("var SPLITS = [5,", "function mmss(s)"),
        ("function sumRows(m)", "function tickEta()"),
        ("function tickGlance()", "function tickPlain()"),
        ("var COMBAT_LOG =", "var vb = { put:"),
        ("var TIMER_DEF =", r#"widget({ id: "itemcd","#),
        (r#"widget({ id: "strafe","#, r#"widget({ id: "music","#),
        (r#"xW("keys","#, r#"xW("death","#),
        (r#"xW("split","#, r#"xW("eta","#),
        ("function sampleRows(", "var win = null, tab ="),
        ("function sampleTimers(", "PREVIEW.colours ="),
        ("PREVIEW.timers =", "function previewTabMap("),
        ("PREVIEW.stats =", "PREVIEW.profiles ="),
        ("PAGES.timers =", "function musOnChanged()"),
        ("PAGES.about =", "var toastP ="),
        ("var tour = { p: null", "var escBtn = null,"),
        ("var PRESETS = {", "function layoutMenu()"),
        (r#"{ id: "timers", n:"# , r#"{ id: "ult", n:"#),
        (r#"{ id: "keys", n:"# , r#"{ id: "sounds", n:"#),
        (r#"{ id: "strafe", name:"# , "];\n    var KB ="),
    ] { swap(s, start, end, "")?; }
    // Single-line entries are translated. Match the stable identifier only.
    for prefix in [
        r#"["stats", function () { stx.ui"#, r#"["guides", function () { sf.ui"#,
        r#"{ id: "stats", n:"#, r#"{ id: "strafe", n:"#, r#"{ id: "zip", n:"#,
        r#"{ id: "w_timers","#, r#"{ id: "w_powerups","#, r#"{ id: "w_stats","#,
        r#"{ id: "w_strafe","#, r#"{ id: "w_zip","#,
        "if (tourOn()) tourEnd(", "if (tourOn()) return;",
        r#"item("cl_ui_builtin","#, "if (x.built) { cfg.dockStyle =",
    ] { swap(s, prefix, "\n", "")?; }
    swap(s, "var bi = { timers: cfg.dockStyle", "music: tagOn()", "var bi = { ")?;
    edit(s, "gpSharp(), builtInNow(),", "gpSharp(), tagOn(),")?;
    edit(s, "PRESETS.classic();", "setGroups([]); WIDGETS.forEach(function (w) { if (!w.game) setGroupEntry([w.id], defSpot(w.id)); });")?;
    edit(s, "vhud: function (b) {", "vhud: function (b) {\n            function rehud() { $.Schedule(0.05, refreshPage); }")?;
    swap(s, r#"menuHead(m, vLangText("Пресеты","Presets"));"#, "if (HUD_DRAG) {", "")?;
    edit(s, "cfg.strafe.key = sfK; sfKeyBind();", "cfg.strafe.key = sfK;")?;
    edit(s, "!(winOpen() || tourOn())", "!winOpen()")?;
    edit(s, "winOpen() ? win : tour.p", "win")?;
    edit(s, " || tourOn()) return;", ") return;")?;
    edit(s, " && !tourOn() && ", " && ")?;
    edit(s, " $.Schedule(0.4, newsMaybe);", "")?;
    swap(s, "function tickExtras() {", "// ---- 4i.", r#"function tickExtras() {
        if (!cfg.ex) return;
        if (abtOn() || abt.on) abtTick();
        if (tick % 4 === 3) vbTick();
        if (xOn("ab")) { xt.ab = abRead(); var u = xt.ab && xUi("abil", "", abBuild); if (u) abPaint(u, xt.ab); }
        else xt.ab = null;
        if (xOn("die") || xt.die || xt.tapeOn) tickDie();
        if (xt.die) xUi("death", "d" + xt.die.n, function (sl, k) { return dieBuild(sl, k, xt.die); });
        if (tick % 4 === 3) { if (xOn("eta") || xt.eta) tickEta(); tickPlain(); }
        if (xt.eta) { var e = xUi("eta", "", etaBuild); if (e) etaPaint(e, xt.eta); }
    }

    "#)?;
    // Never create containers for disabled widgets. A hidden group is
    // released by the original keep/killHost pass and rebuilt on demand.
    edit(s, "var key = gkey(g), hs = hosts[key], mirror =", r#"if (!editing && !g.ids.some(function (id) { return onOf(WID[id]); })) return;
            var key = gkey(g), hs = hosts[key], mirror ="#)?;
    edit(s, "var on = partOn(\"shop\"), sh = on ? shopRoot() : null;", r#"var on = globalCls("gShopOpen") && partOn("shop"), sh = on ? shopRoot() : null;"#)?;
    edit(s, "if (!thQ.length) thQ = paintGroups().map", "if (!thQ.length) thQ = paintGroups().filter(function (g) { return partOn(g.id); }).map")?;
    edit(s, "preloadShop(); shopFollow(); upLoop();", "shopFollow(); upLoop();")?;
    edit(s, "var t = Date.now(); if (t - clkWalk < 10000) return null; clkWalk = t;",
        "if (clkWalk >= 2) return null; clkWalk++;")?;
    edit(s, "if (c) return (clkP = c);", "if (c) { clkWalk = 0; return (clkP = c); }")?;
    swap(s, "function loop() {\n        if (!running) return;\n        if (!valid(layer))", "// build.py's prebake step", RUNTIME)?;
    let hint=s.find("// first-run hint, once").ok_or("CustomLock: startup hook")?;
    let end=s.rfind("})();").filter(|&i|i>hint).ok_or("CustomLock: end")?;
    s.replace_range(hint..end, "");
    Ok(())
}
