// Keep the HUD++ helpers private so their "root" cannot shadow CustomLock's root().
function vasuWidgets() {
    if (!valid(HUD_P)) return;
    if (!vasuWidgets.tick) vasuWidgets.tick = vasuInitWidgets();
    vasuWidgets.tick();
}

function vasuInitWidgets() {
    var root = HUD_P, ok = valid, slots = [], hideout = true, vasuCheck = null, buysOn = false;
    function now() { return Date.now(); }
    function find(id) { return byId(id); }
    function make(type, parent, id) {
        var p = parent.FindChildTraverse(id);
        return ok(p) ? p : $.CreatePanel(type, parent, id, { hittest: "false", hittestchildren: "false" });
    }

    __RINGS__

    function enableBuys() {
        __BUYS__
    }

    function copyName(s, src, dest) {
        var p = s.card, from = s[src], label = s[dest];
        if (!ok(from)) s[src] = from = p.FindChildTraverse(src) || (p.FindChildrenWithClassTraverse(src) || [])[0];
        if (!ok(label)) {
            s[dest] = label = make("Label", p, dest);
            label.AddClass(dest);
        }
        var text = ok(from) ? String(from.text || "") : "";
        if (label.text !== text) label.text = text;
    }

    function prepareBuys(s) {
        copyName(s, "HeroName", "HudppBuyName");
        if (!ok(s.box)) s.box = make("Panel", s.card, "HudppBuys");
        for (var i = s.box.GetChildCount(); i < 2; i++) {
            var tile = $.CreatePanel("Panel", s.box, "", { hittest: "false", hittestchildren: "false" });
            tile.AddClass("HudppBuy");
        }
    }

    function clearBuys(s) {
        if (!ok(s.box)) return;
        for (var i = 0; i < s.box.GetChildCount(); i++) {
            var tile = s.box.GetChild(i);
            // Invalidate scheduled fades before this slot is used again.
            tile.SetAttributeString("HudppBuyTurn", String(1 + (+tile.GetAttributeString("HudppBuyTurn", "0") || 0)));
            tile.RemoveClass("HudppBuyA");
            tile.RemoveClass("HudppBuyB");
            tile.RemoveClass("HudppBuyOut");
        }
    }

    function syncSlots() {
        // tickUlt clears CL's list when its own timers are off. Keep live cards between scans.
        var list = ultFind(), next = [], changed = false;
        if (!list.length) {
            if (slots.some(function (s) { return !ok(s.card); }))
                slots = slots.filter(function (s) { return ok(s.card); });
            return;
        }
        for (var i = 0; i < list.length; i++) {
            var p = list[i].pl;
            if (!ok(p)) continue;
            var s = slots[next.length];
            if (!s || s.card !== p) { s = { card: p }; changed = true; }
            next.push(s);
        }
        // ringTick uses array identity to decide when to pair cards with minimap icons.
        if (changed || next.length !== slots.length) slots = next;
    }

    function checkIcons() {
        if (!ok(ringMap) || ringMap.BHasClass("invert_map") !== ringFlip) ringSlots = null;
        for (var i = 0; i < rings.length; i++) {
            var r = rings[i];
            if (!ok(r.icon) || !ok(r.card) || !ok(r.fill)) { ringSlots = null; continue; }
            if (!ok(r.hover)) r.hover = r.icon.FindChildTraverse("HoverPanel");
            if (!ok(r.hero)) r.hero = r.card.FindChildTraverse("HeroContents");
            var id = ringEntity(r.hover);
            if (id < 0 || id !== ringEntity(r.hero) || r.icon.BHasClass("localplayer") ||
                !r.icon.BHasClass("map_button") || (r.entity !== undefined && id !== r.entity)) {
                ringSlots = null;
                r.raw = null;
            }
            r.entity = id;
            if (r.on && !ok(r.bar)) r.redo = true;
            if (r.us && !ok(r.ult)) r.us = 0;
        }
    }

    return function () {
        var v = cfg.vasu;
        // Missing heroes are faded by CSS on the native player panels.
        hideout = !(v.rings || v.mmult) || hideoutNow();
        if (buysOn && !v.buys) slots.forEach(clearBuys);
        buysOn = v.buys;
        if (v.names || v.buys || !hideout) syncSlots();
        for (var i = 0; i < slots.length && (v.names || v.buys); i++) {
            if (v.names) copyName(slots[i], "PlayerName", "HudppName");
            if (v.buys) prepareBuys(slots[i]);
        }
        if (v.buys && !vasuCheck) enableBuys();
        if (vasuCheck) vasuCheck(); // Also disarm while disabled so old purchases stay hidden.
        if (!hideout) checkIcons();
        if (!hideout || rings.length) ringTick();
        for (var n = 0; n < rings.length; n++) {
            var r = rings[n], c = ok(r.icon) && r.icon.BHasClass("enemy") ? v.mmE : v.mmF;
            if (ok(r.bar) && (r.tint !== c || r.tinted !== r.bar)) { r.bar.style.backgroundColor = r.tint = c; r.tinted = r.bar; }
        }
        if (hideout) ringSlots = null;
    };
}
