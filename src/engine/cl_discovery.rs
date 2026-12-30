//! HUD Drag: only the editor enumerates the tree. In play resolve requested
//! parts by ID, keeping both hits and exhausted misses until a real change.
use super::edit;

// Keep the editor's original gpVisit, sorting, skips and forced walk. Remove
// the timed gpStale / gpMissAt path, including its asynchronous completion.
const CUTS: &[(&str, &str, &str)] = &[
    (r#"function gpStale() {"#, r#"function gpWant() {"#, r#""#),
    (
        r#"function gpFind(force) {"#,
        r#"while (stack.length && n < 40000)"#,
        r#"function gpFind(force) {
        if (!force || !editing || !HUD_DRAG || !IN_HUD) return;
        gpMemo = {};
        var V = gpWant(), stack = [[R, 0]], n = 0;
        "#,
    ),
];

const EDITS: &[(&str, &str)] = &[
    (
        r#"var gpList = {}, gpFoundAt = 0;"#,
        r#"var gpList = {}, gpMemo = {}, gpIds, gpRoot = HUD_P, gpLost;
    var gpDelay = [400, 1600, 6000], gpFeedOn = false;
    // Stock HUD and HudppRateSrc_low both contain these anchors. In particular
    // the shop's own copy of the soul counter must never take the offset.
    var gpScope = {g_souls:"StatsAndModsContainer", g_items:"StatsAndModsContainer",
        g_active:"AbilitiesContainer", g_abilities:"AbilitiesContainer",
        g_minimap:"gameplay_hud", g_health:"gameplay_hud", g_damage:"gameplay_hud"};
    function gpHud() {
        var root = HUD_P;
        if (!valid(root)) {
            if (valid(gpRoot)) return gpRoot;
            if (!gpLost || gpLost.layout !== cfg.layout || gpLost.match !== inMatch)
                gpLost = {layout:cfg.layout, match:inMatch, tries:0};
            if (!gpAttempt(gpLost)) return null;
            try {
                if (valid(ctx)) root = upFind(ctx, function (p) { return p.paneltype === "CitadelHud" || p.id === "Hud"; });
            } catch (e) { }
            if (!valid(root)) try { root = R.FindChildTraverse("Hud"); } catch (e) { }
            if (!valid(root)) try {
                root = upFind(R.FindChildTraverse("gameplay_hud"), function (p) { return p.paneltype === "CitadelHud"; });
            } catch (e) { }
            if (!valid(root)) return null;
        }
        if (root !== gpRoot) {
            gpRoot = root; gpLost = null;
            gpMemo = {}; gpList = {}; gpBoxC = {};
        }
        return root;
    }
    function gpAttempt(m) {
        var now = Date.now();
        if (m.tries > gpDelay.length || now < m.next) return false;
        m.next = now + (gpDelay[m.tries++] || 0);
        return true;
    }
    function gpLive(p) {
        try { return valid(p) && valid(p.GetParent()); } catch (e) { return false; }
    }
    function gpTarget(root, scope, id) {
        try {
            var p = scope.FindChildTraverse(id);
            if (!valid(p) && scope !== root) p = root.FindChildTraverse(id);
            if (!gpLive(p)) return null;
            // Apply the same exclusions as gpVisit, including nested parts.
            for (var q = p, n = 0; q && n < 42; q = q.GetParent(), n++) {
                if (q === root) return p;
                var k = q.id || "";
                if (GP_SKIP[q.paneltype] || k === "TopBar" || /^cl_(?!lift_)/.test(k) || (q !== p && gpIds[k])) break;
            }
        } catch (e) { }
        return null;
    }"#,
    ),
    (
        r#"function gpPanels(w) { if (w.ext) return []; gpFind(false); return gpList[w.id] || []; }"#,
        r#"function gpPanels(w) {
        if (!HUD_DRAG || !IN_HUD || !w.gids || w.ext) return [];
        var key = w.id;
        if (editing) {
            if (!gpScanned) gpScan();
            return gpList[key] || [];
        }
        var root = gpHud();
        if (!root) return [];
        var ps = gpList[key] || [], m = gpMemo[key], lost = !ps.every(gpLive);
        if (!lost && m && m.ready) return ps;
        // Late creation gets three retries on existing calls, never a timer.
        // A new layout, a match, or the relevant Tab transition can wake a miss.
        var tab = key === "g_minimap" ? tabBig.on : key === "g_stats" && scoreboardOpen();
        if (lost || !m || m.layout !== cfg.layout || m.match !== inMatch || m.tab !== tab || (m.scope && !valid(m.scope))) {
            m = gpMemo[key] = {layout:cfg.layout, match:inMatch, tab:tab, tries:0};
        }
        if (!gpAttempt(m)) return ps;
        if (!gpIds) gpIds = gpWant().want;
        // Use live editor results (including lifted parts and duplicate IDs).
        var next = lost ? ps.filter(gpLive) : ps.slice(), complete = true;
        for (var i = 0; i < w.gids.length; i++) {
            var id = w.gids[i];
            if (!next.some(function (p) { return p.id === id; })) {
                if (!m.scope && gpScope[key]) {
                    try { m.scope = root.FindChildTraverse(gpScope[key]); } catch (e) { }
                    if (!valid(m.scope)) m.scope = null;
                }
                var p = gpTarget(root, m.scope || root, id);
                if (p) next.push(p); else complete = false;
            }
            // These outer panels contain the remaining fallback IDs.
            if (!i && next.length && next[0].id === id &&
                (key === "g_minimap" || key === "g_health" || key === "g_souls")) break;
        }
        next.sort(function (a,b) { return w.gids.indexOf(a.id) - w.gids.indexOf(b.id); });
        m.ready = complete;
        if (complete) m.scope = m.layout = null;
        if (lost || next.length !== ps.length) delete gpBoxC[key];
        return gpList[key] = next;
    }"#,
    ),
    (
        r#"if (gpScanned || !HUD_DRAG || !IN_HUD) return; gpScanned = true;"#,
        r#"if (!editing || gpScanned || !HUD_DRAG || !IN_HUD) return; gpScanned = true;"#,
    ),
    (
        r#"gpModeTest();
        WIDGETS.forEach(function (w) { try { applyPart(w); } catch (e) { logErr("HUD Drag " + w.id, e); } });"#,
        r#"if (editing) gpModeTest();
        GAME_PARTS.forEach(function (part) {
            var w = WID[part[0]];
            if (!w || w.ext) return;
            try {
                if (!editing) {
                    var e = cfg.layout.w[w.id], map = w.id === "g_minimap", feed = w.id === "g_feed";
                    // A previous offset or compact feed gets one final pass on reset.
                    if (!gpSet[w.id] && !(e && (+e.x || +e.y || (+e.s || 1) !== 1)) &&
                        !(map && (tabBig.on || (gpLiftN && tabBigF() <= 1 && gpLifts[gpLKey(w, 0)]))) &&
                        !(feed && (cfg.compactFeed || gpFeedOn))) {
                        if (gpMemo[w.id] && !gpMemo[w.id].ready && (map || feed)) delete gpMemo[w.id];
                        return;
                    }
                    if (!gpMode) gpModeTest();
                }
                applyPart(w);
            } catch (e) { logErr("HUD Drag " + w.id, e); }
        });
        gpFeedOn = !!cfg.compactFeed;"#,
    ),
    (
        r#"if (!on && !gpSet[w.id] && !editing && !gpLiftN && w.id !== "g_minimap" && !(cfg.compactFeed && w.gids && w.gids.indexOf("DataFeed") >= 0) && gpFoundAt && tick > 8 && tick % 8 !== 0) return;"#,
        r#""#,
    ),
];

pub(super) fn patch(src: &mut String) -> super::R<()> {
    for &(start, end, replacement) in CUTS {
        let from = super::part(src, start, end)?.to_owned();
        edit(src, &from, replacement)?;
    }
    for &(from, to) in EDITS {
        edit(src, from, to)?;
    }
    Ok(())
}
