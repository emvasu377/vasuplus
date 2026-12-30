//! Frame pacing for the merged HUD. No installs or changes to the cached sources.
use super::{edit, vpk, vres, R};

pub(super) const HUD: &str = "panorama/layout/hud.vxml_c";
pub(super) const RATE: &str = "panorama/scripts/hudpp_rate.vjs_c";
pub(super) const STATS: &str = "panorama/scripts/hudpp_stats.vjs_c";
pub(super) const STYLE: &str = "panorama/styles/hudpp_rate.vcss_c";

// Only wrap a recognized game layout. If Valve changes its structure the
// unwrapped HUD still works. Keep all three dependencies or none at all.
pub(super) fn add(files: &mut vpk::Files, hud: &vpk::Files, game: &str) -> R<()> {
    let (Some(template), Some(rate), Some(stats), Some(style)) =
        (hud.get(HUD), hud.get(RATE), hud.get(STATS), hud.get(STYLE))
    else { return Ok(()) };
    let stock = vpk::read_game(game, &[HUD])?;
    let Some(layout) = stock.get(HUD).and_then(|s| crate::layouts::rate_layout(s, template))
    else { return Ok(()) };
    let rate = vres::edit_data(rate, |mut js| {
        edit(&mut js, r#""ShowEscapeMenu"];"#, r#""ShowEscapeMenu", "VasuEditor"];"#)?;
        edit(&mut js, r#"["top", 30]"#, r#"["top", 24]"#)?;
        Ok(js)
    })?;
    files.insert(HUD.into(), layout);
    files.insert(RATE.into(), rate);
    files.insert(STATS.into(), stats.clone());
    files.insert(STYLE.into(), style.clone());
    Ok(())
}

const EDITS: &[(&str, &str)] = &[
    (r#"else if (type) found = findIn(c, ok, type === "Label" ? 4 : 8);"#,
     r#"else if (type === "CitadelHudTopBarPlayer" && c === byId("TopBar") && bars.length && bars.every(function (b) { return valid(b.p); })) {
                    // readBars already found these players. Don't walk the entire contents of all cards a second time.
                    found = bars.map(function (b) { return b.p; }).filter(ok);
                } else if (type) found = findIn(c, ok, type === "Label" ? 4 : 8);"#),
    // The full in-match diagnostic clears every colour cache. Leave it available on About.
    (r#"if (inMatch && !diagDone && tick > 40) { diagDone = true; st("diag", function () { diag("in match"); }); }"#,
     r#""#),
    (r#"if (!upd.checked && store.state"#,
     r#"if ((!IN_HUD || !inMatch || escOpen()) && !upd.checked && store.state"#),
    // Inspect the upgrade panel when visible. Keep the fast response on Tab.
    (r#"if (!scoreboardOpen() && pipSeen) return;"#,
     r#"if (!scoreboardOpen()) return;"#),
    (r#"$.Schedule(0.1, upLoop);"#,
     r#"$.Schedule(inMatch && !scoreboardOpen() ? 0.25 : 0.1, upLoop);"#),
    (r#"if (shopSeen) paintPart("shop", partOn("shop")); paintPart("pips", partOn("pips"));"#,
     r#"if (shopSeen) paintPart("shop", partOn("shop")); if (scoreboardOpen()) paintPart("pips", partOn("pips"));"#),
    // Do not reapply neutral transforms on every tick. Reset moved parts immediately.
    (r#"var was = gpSet[w.id], ps = gpPanels(w)"#,
     r#"if (!on && !gpSet[w.id] && !editing && !gpLiftN && w.id !== "g_minimap" && !(cfg.compactFeed && w.gids && w.gids.indexOf("DataFeed") >= 0) && gpFoundAt && tick > 8 && tick % 8 !== 0) return;
        var was = gpSet[w.id], ps = gpPanels(w)"#),
    // Bound the background scan to the HUD. The interactive editor still scans the whole tree.
    (r#"st: [[R, 0]], maxD: 41, cap: 40000"#,
     r#"st: [[HUD_P || R, 0]], maxD: 41, cap: 40000"#),
    (r#"var V = gpWant(), stack = [[R, 0]]"#,
     r#"var V = gpWant(), stack = [[force ? R : (HUD_P || R), 0]]"#),
    (r#"var SLICE = 200,"#,
     r#"var SLICE = 96,"#),
    (r#"n < SLICE && Date.now() - t0 < 2"#,
     r#"n < SLICE && Date.now() - t0 < 1"#),
    // Read a cooldown once per update, including the radial fallback.
    (r#"var f = ultSweep(u); if (f === null)"#,
     r#"var f = u.fRead === t ? u.fPrev : ultSweep(u); if (f === null)"#),
    (r#"u.fPrev = f;"#,
     r#"u.fPrev = f; u.fRead = t;"#),
    (r#"try { tb = String($.Localize("{d:ult_cooldown}""#,
     r#"if (a !== null) { u.raw = "label " + ta; return a; }
        try { tb = String($.Localize("{d:ult_cooldown}""#),
    // Cache only live controls, never the values displayed on them.
    (r#"function icName(p) { var l = byClass(p, "ability_name", 6)[0];"#,
     r#"function icLabel(p, key) {
        var saved = p._vasuLabels || (p._vasuLabels = {}), e = saved[key], now = Date.now();
        if (e && now < e.until && (!e.panel || valid(e.panel))) return e.panel;
        var panel = byClass(p, key, 6)[0];
        saved[key] = { panel: panel, until: now + (panel ? 2000 : 250) };
        return panel;
    }
    function icName(p) { var l = icLabel(p, "ability_name");"#),
    (r#"var name = icName(p), lab = byClass(p, "cooldown_timer", 6)[0]"#,
     r#"var name = icName(p), lab = cl.indexOf("cooling_down") >= 0 ? icLabel(p, "cooldown_timer") : null"#),
    (r#"if (u) return u;
        var cs = Object.keys(t.c);"#,
     r#"if (u) return u;
        if (name && p._vasuIcon && p._vasuIcon.name === name && p.BHasClass(p._vasuIcon.cls)) return t.c[p._vasuIcon.cls];
        var cs = Object.keys(t.c);"#),
    (r#"if (p.BHasClass(cs[i])) return t.c[cs[i]];"#,
     r#"if (p.BHasClass(cs[i])) { p._vasuIcon = {name: name, cls: cs[i]}; return t.c[cs[i]]; }"#),
    // Allow the original HUD to paint directly while dragging.
    (r#"tab = ""; editing = false; ed.back = null;"#,
     r#"tab = ""; editing = false; if (valid(HUD_P) && HUD_P.SetHasClass) HUD_P.SetHasClass("VasuEditor", false); ed.back = null;"#),
    (r#"function buildEditor(again) {"#,
     r#"function buildEditor(again) {
        if (valid(HUD_P) && HUD_P.SetHasClass) HUD_P.SetHasClass("VasuEditor", true);"#),
    // A stats panel created on demand must not inherit a stale or empty target list.
    (r#"if (cstat.list && t - cstat.at < 5000) return cstat.list;"#,
     r#"if (cstat.list && t - cstat.at < 5000 && (!cstat.list.length || valid(cstat.list[0][0]))) return cstat.list;"#),
    (r#"return (cstat.list = out);"#,
     r#"if (!out.length) cstat.list = null; else cstat.list = out;
        return out;"#),
    (r#"if (cfg.compactStats) {"#,
     r#"if (cfg.compactStats) {
            if (!editing && !scoreboardOpen() && !globalCls("gShopOpen") && !globalCls("gDetailView")) return;"#),
    (r#"try { tickUpgrades(); }"#,
     r#"try {
            if (IN_HUD && cfg.compactStats && (scoreboardOpen() || globalCls("gShopOpen") || globalCls("gDetailView")) &&
                (!cstat.list || !cstat.list.length || !valid(cstat.list[0][0]))) compactStats();
            tickUpgrades();
        }"#),
    // Spread colour refresh and cooldown work across different ticks.
    (r#"for (var n = 0; n < 2 && thQ.length;"#,
     r#"for (var n = 0; n < (editing ? 2 : 1) && thQ.length;"#),
    (r#"st("ult timers", tickUlt);"#,
     r#"if (tick % 2 || editing || scoreboardOpen()) st("ult timers", tickUlt);"#),
    (r#"if (IN_HUD) placeHosts(); } });"#,
     r#"if (IN_HUD && (editing || tick % 2 || tick <= 8)) placeHosts(); } });"#),
    (r#"st("start-up settings", function () { keepItemTags(false); applyMySet(false); xhThemedBoot(); });"#,
     r#"if (!IN_HUD || !inMatch || tick < 48 || tick % 4 === 0) st("start-up settings", function () { keepItemTags(false); applyMySet(false); xhThemedBoot(); });"#),
    // CustomLock ships keyframes for eight presets. Other colours use their static tint.
    (r#"function kfName(kind, c) { return "cl_kf_" + String(kind).charAt(2) + "_" + String(c).slice(1, 7).toLowerCase(); }"#,
     r#"function kfName(kind, c) {
        var rgb = String(c).slice(1, 7).toLowerCase();
        return /^(ec9719|ffed79|70f8c1|85b5ff|9bd34a|ff6a55|ce90ff|ffefd7)$/.test(rgb) ? "cl_kf_" + String(kind).charAt(2) + "_" + rgb : "none";
    }"#),
];

pub(super) fn patch(src: &mut String) -> R<()> {
    for &(from, to) in EDITS {
        edit(src, from, to)?;
    }
    Ok(())
}
