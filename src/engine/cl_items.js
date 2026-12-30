function icHas(p, child, cls) {
        return p.BHasClass(cls) || (child && child.BHasClass(cls));
    }

    function icRead() {
        var t = Date.now(), which = icWhich(), out = [], slot = 0;
        // Enumerate both menus in display order. Even valid buttons can be
        // detached or reordered, and empty slots count towards unnamed keys.
        function read(root, pas) {
            var buttons = byClass(root, "ability_container", 6);
            for (var i = 0; i < buttons.length; i++, slot++) {
                var p = buttons[i];
                if (!valid(p) || p.BHasClass("empty") || p.BHasClass("Hidden")) continue;
                var child;
                try { child = p.GetChild(0); } catch (e) { child = kidsOf(p)[0]; }
                if (child && !valid(child)) child = null;
                if (child && (child.BHasClass("empty") || child.BHasClass("Hidden"))) continue;
                if (!pas && icHas(p, child, "item_passive")) continue;

                var name = icName(p), tx = "", sec = 0;
                if (icHas(p, child, "cooling_down")) {
                    var lab = icLabel(p, "cooldown_timer");
                    tx = lab ? String(labelText(lab) || "") : "";
                    var m = /\d+(\.\d+)?/.exec(tx);
                    if (m) sec = parseFloat(m[0]);
                }
                var cool = sec > 0;
                if (!name && !cool) continue;
                var normalized = icKey(name), key = normalized || ("slot" + slot);
                if (pas && sec < 3 && !(ic.cd[key] && ic.cd[key].on) && !icPassiveKnown(p, name)) continue;
                if (name) { icKnow(name); if (icHidden(name, normalized)) continue; }

                var ch = null;
                if (icHas(p, child, "uses_charges")) {
                    var counter = icLabel(p, "charges");
                    var cm = counter && /\d+/.exec(String(labelText(counter) || ""));
                    if (cm) ch = parseInt(cm[0], 10);
                }
                var pic = icPic(p, name);
                out.push({ key: key, name: name, pic: pic, cool: cool, sec: sec, ch: ch, pas: pas, chg: pas && icMeter() ? icCharges(p, name, normalized) : 0 });
                if (ic.logs < 10 && !ic.seen[key]) {
                    ic.seen[key] = 1; ic.logs++;
                    log("item cooldowns: '" + (name || "?") + "' - picture " + (pic ? "found" : "not found (initials)") + ", classes '" + icClasses(p).join(" ") + "', timer '" + tx + "'");
                }
            }
        }
        if (which !== "pas") {
            if (!valid(ic.menu) && t - ic.menuAt > 3000) { ic.menuAt = t; ic.menu = byId("ActiveAbilitiesMenu", 10000); }
            if (ic.menu) read(ic.menu, false);
        }
        if (which !== "act") {
            if (!valid(ic.pas) && t - ic.pasAt > 3000) { ic.pasAt = t; ic.pas = byId("hud_passive_items", 10000); }
            if (ic.pas) read(ic.pas, true);
        }
        return out;
    }

    function icTrim(ui, n) {
        while (ui.tiles.length > n) {
            var tile = ui.tiles.pop();
            if (valid(tile.o)) tile.o.DeleteAsync(0);
        }
    }

    // Keep unchanged tiles when a neighbour starts or finishes a cooldown.
    function icTileAt(ui, i, x, accent) {
        var a = ui.tiles, tile;
        for (var j = i; j < a.length; j++) {
            var u = a[j];
            if (u.key === x.key && u.art === x.pic && u.pas === x.pas && u.accent === accent &&
                valid(u.o) && valid(u.lab) && valid(u.shade) && valid(u.chl) &&
                (!u.pic || valid(u.pic)) && (!u.pct || valid(u.pct))) {
                if (j === i) return u;
                tile = a.splice(j, 1)[0];
                break;
            }
        }
        if (!tile) {
            tile = icTile(ui.row, x, ui.k);
            tile.key = x.key; tile.art = x.pic; tile.pas = x.pas; tile.accent = accent;
        }
        if (i < a.length) {
            try {
                if (valid(a[i].o) && ui.row.MoveChildBefore) ui.row.MoveChildBefore(tile.o, a[i].o);
                else icTrim(ui, i);
            } catch (e) { icTrim(ui, i); }
        }
        a.splice(i, 0, tile);
        return tile;
    }

    function icDraw() {
        var mg = icMerged();
        if (mg !== ic.wasMerged) { ic.wasMerged = mg; if (!mg) icUnmerge(); icReset(); rebuildHud(); }
        var sl = mg ? icMergeSlot() : liveSlot("itemcd");
        if (!sl) { icReset(); return; }
        var k = mg ? 32 / IC_T : wk("itemcd"), ui = ic.ui;
        if (ic.slot !== sl || !ui || ui.k !== k || !valid(ui.row)) {
            icReset();
            if (mg) kidsOf(sl).forEach(function (q) { if (valid(q)) q.DeleteAsync(0); });
            if (ic.slot !== sl) ic.hostOp = undefined;
            ic.slot = sl; ui = ic.ui = icBuild(sl, [], k, mg); ui.k = k;
        }
        var now = Date.now(), all = cfg.itemcd.mode === "all", any = false, n = 0, accent;
        for (var i = 0; i < ic.items.length; i++) {
            var x = ic.items[i], charge = x.chg ? icCharge(x, now) : 1;
            if (!all && !x.cool && charge >= 1) continue;
            if (x.chg && !accent) accent = accentNow();
            var u = icTileAt(ui, n++, x, x.chg ? accent : null);
            var c = ic.cd[x.key], left = c && c.on ? Math.max(0, (c.end - now) / 1000) : 0;
            if (left > 0 || charge < 1) any = true;
            icPaint(u, x, left, c ? c.tot : 0, charge);
        }
        icTrim(ui, n);
        if (!mg) {
            var st = ws.itemcd, hs = st && st.host, solo = hs && hs.g.ids.length === 1 && valid(hs.p) && bgOn("itemcd");
            var cov = hudCovered(), op = (n && !cov) || !solo ? null : "0", ro = cov ? "0" : null;
            if ((ui.op || null) !== ro) { ui.op = ro; ui.row.style.opacity = ro === null ? "1" : ro; }
            if (solo && ic.hostOp !== op) { ic.hostOp = op; hs.p.style.opacity = op === null ? "1" : op; }
        }
        if (any) icAnim();
    }
