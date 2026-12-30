// Keep the result per group, including the identity of the panels it belongs to.
// Panel lookups have their own lifetime (partCache). Expiry does not imply a repaint.
var colourState = {}, watchParts = [], watchIndex = 0;
function paintPart(key, on) {
    var g = GROUP[key], old = colourState[key], bk = bakedNow(key);
    if (bk && !MIXED[key]) on = false;
    if (!on && !(old && old.on)) return;
    var list = on ? partTargets(key) : [];
    if (key === "shop" && list.length && shopBusy(list[0][0])) on = false;
    var stamp = on ? bakeKey(key) : "", dyn = !!(g && g.dyn);
    var same = old && old.on === on && old.stamp === stamp && old.bk === bk;
    if (!same || old.list !== list) {
        var rules = [], shown = [], values = same ? old.values : {};
        if (on) for (var i = 0; i < list.length; i++) {
            var x = list[i], p = x[0];
            if (!valid(p)) continue;
            var live = typeof x[2] === "function", kind = live ? x[2](p) : x[2];
            var skip = bk && x[4] === "b";
            if (!skip && !(kind in values)) values[kind] = valueFor(kind, key);
            var entry = [p, x[1], skip ? null : values[kind], x[3]];
            shown.push(entry);
            if (live && !skip) rules.push({ resolve: x[2], kind: kind, entry: entry });
        }
        // A refresh can find the exact same children. Compare the resolved style
        // before touching Panorama or relinquishing a previously owned property.
        var prev = old && old.shown, changed = !prev || prev.length !== shown.length;
        for (var j = 0; !changed && j < shown.length; j++) {
            var a = prev[j], b = shown[j];
            changed = a[0] !== b[0] || a[1] !== b[1] || a[2] !== b[2] || a[3] !== b[3];
        }
        if (changed) styleList("p_" + key, shown, dyn && on);
        colourState[key] = { on: on, bk: bk, stamp: stamp, list: list,
            values: values, rules: rules, shown: shown };
        if (g && g.css) painted[key] = on;
    } else if (on) {
        // Upgrade pips, spent stamina and other CSS state can change without
        // rebuilding any panel. Only evaluate the conditional rules in this case.
        for (var n = 0; n < old.rules.length; n++) {
            var rule = old.rules[n], row = rule.entry, panel = row[0];
            if (!valid(panel)) { partCache[key] = null; continue; }
            var next = rule.resolve(panel);
            if (next === rule.kind) continue;
            if (!(next in old.values)) old.values[next] = valueFor(next, key);
            var v = old.values[next];
            if (v !== row[2]) {
                setStyle(panel, row[1], v, "p_" + key + "|" + pidOf(panel) + "|" + row[1], row[3], true);
                row[2] = v;
            }
            rule.kind = next;
        }
    }
    if (key === "shop") shopAccent(on && (!!HUD_STYLES[shopStyleNow()] || modeOf("shop") === "custom") && list[0] ? list[0][0] : null);
}

function themeSlice() {
    // Dynamic children may arrive after the parent. A bounded, round-robin
    // validity check also handles the game replacing a panel without an event.
    if (!watchParts.length) return;
    if (watchIndex >= watchParts.length) watchIndex = 0;
    var id = watchParts[watchIndex++], c = partCache[id], s = colourState[id];
    if (SHOP_G[id] && id !== "quickbuy" && !globalCls("gShopOpen")) return;
    if (c && c.list.length && !c.list.every(function (x) { return valid(x[0]); })) {
        partCache[id] = c = null;
    }
    if (!s || !c || s.list !== c.list || s.rules.length || bakeState[id] === "wait" ||
            partTargets(id) !== s.list) paintPart(id, partOn(id));
}

var lastCross, lastAlpha, lastCb, lastBars = [];
function applyTheme(periodic) {
    if (!IN_HUD) return;
    if (!periodic) {
        preClasses();
        watchParts = []; watchIndex = 0;
        paintGroups().forEach(function (g) {
            var id = g.id, on = partOn(id);
            paintPart(id, on);
            if (on && id !== "abilities" && id !== "pips" && id !== "shop") watchParts.push(id);
        });
        if (dashRings.length) dimRings(partOn("abilities"));
    }
    var xh = byId("crosshair"), alpha = cfg.xhairA < 100 ? String(cfg.xhairA / 100) : null;
    if (xh !== lastCross || alpha !== lastAlpha) {
        setStyle(xh, "opacity", alpha, "xha");
        lastCross = xh; lastAlpha = alpha;
    }
    var cb = CB[cfg.cb];
    if (!cb && !lastCb) return;
    if (cb === lastCb && bars.length === lastBars.length && bars.every(function (b, i) {
        return lastBars[i].fill === b.fill && lastBars[i].team === b.team;
    })) return;
    lastCb = cb;
    lastBars = bars.map(function (b) { return {fill:b.fill, team:b.team}; });
    styleList("cb", bars.filter(function (b) { return valid(b.fill); }).map(function (b) {
        return [b.fill, "washColor", cb ? (b.team === "TeamEnemy" ? cb[1] : cb[0]) : null, null];
    }), false);
}
