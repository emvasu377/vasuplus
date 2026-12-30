    // Inside vasu. The outer HUD tick provides clockNow in whole match seconds.
    function timersPage(b, u) {
        section(b, tr("Таймеры на миникарте", "Minimap timers"));
        u.toggle("mmRunes", tr("Руны на мостах", "Bridge buffs"),
            tr("Отсчёт на каждом мосту скрывается, пока там есть руна.", "Each bridge countdown hides while its buff is available."));
        u.toggle("mmRift", tr("Нестабильный разлом", "Unstable Rift"),
            tr("Интервал появления, затем отсчёт по сигналу игры.", "Spawn window, then a countdown from the game's warning."));
        u.toggle("mmBoss", tr("Мидбосс", "Mid Boss"),
            tr("Время до появления по игровому таймеру.", "The game's countdown to the next spawn."));
    }

    function initMapTimers() {
        var find = byId, bridgeOn = false, strip, stripOn = false, riftCell, bossCell;
        function make(type, parent, id) {
            var p = parent.FindChildTraverse(id);
            return ok(p) ? p : $.CreatePanel(type, parent, id, { hittest: "false", hittestchildren: "false" });
        }
        function gameSec() { return clockNow; }
        function has(p, classes) { return classes.some(function (c) { return p.BHasClass(c); }); }

        // HUD++ clean_minimap.js: two independent bridge markers and the 5-minute cycle.
        __BRIDGE__

        function marker(cls) {
            var m = find("hud_minimap"), list = ok(m) && m.FindChildrenWithClassTraverse(cls);
            for (var i = 0; list && i < list.length; i++)
                if (ok(list[i]) && list[i].BHasClass("map_button")) return list[i];
            return null;
        }

        // HUD++ estimates a two-minute window. Once the game signals the rift,
        // keep the live state even when the estimated window has passed.
        var rift, riftAt = 0, warnEnd = 0, scanAt = 0;
        function riftText(s) {
            // The earliest warning is at 11:00, 80 seconds before the window centre.
            if (!riftAt) riftAt = 740 + Math.max(0, Math.floor((s - 660) / 420)) * 420;
            if (s >= riftAt - 90 && !ok(rift) && s >= scanAt) {
                rift = marker("capture_point");
                scanAt = s + 2;
            }
            if (ok(rift) && rift.BHasClass("koth_warning")) {
                if (!warnEnd) warnEnd = s + 20;
                if (s < warnEnd) return fmt(warnEnd - s);
            } else if (ok(rift) && rift.BHasClass("active")) {
                warnEnd = s;
            } else {
                if (warnEnd || s > riftAt + 60) { riftAt += 420; warnEnd = 0; rift = null; }
                return fmt(Math.max(0, riftAt - 60 - s)) + "–" + fmt(riftAt + 60 - s);
            }
            return tr("Активен", "Active");
        }

        // The game's spawn clock accounts for actual kills. Never use the
        // Rejuvenator buff's duration as the next boss spawn.
        var boss, spawn, topLabel, bossScan = 0;
        function seconds(p) {
            if (!ok(p)) return null;
            var text = labelText(p).trim();
            return /^\d{1,4}$/.test(text) ? +text : parseClock(text);
        }
        function bossText(s) {
            if (!ok(boss) && s >= bossScan) { boss = marker("mid_boss"); bossScan = s + 5; spawn = null; }
            var top = find("RejuvenatorTimer");
            if ((ok(boss) && boss.BHasClass("midboss_spawned")) || (ok(top) && top.BHasClass("midboss_available")))
                return tr("Жив", "Alive");
            if (ok(top) && top.BHasClass("midboss_cooldown")) {
                if (!ok(topLabel)) topLabel = (top.FindChildrenWithClassTraverse("midbossTimerLabel") || [])[0];
                var cd = seconds(topLabel);
                if (cd !== null && cd >= 0) return fmt(cd);
            }
            if (ok(boss) && !ok(spawn)) spawn = boss.FindChildTraverse("NextSpawnTimer") || (boss.FindChildrenWithClassTraverse("midboss_timer") || [])[0];
            var left = seconds(spawn);
            return left !== null && left >= 0 ? fmt(left) : "";
        }

        function cell(id, image) {
            var p = make("Panel", strip, id), icon = make("Panel", p, id + "Icon");
            p.AddClass("HudppTime"); icon.AddClass("HudppTimeIcon");
            icon.style.backgroundImage = 'url("s2r://panorama/images/minimap/' + image + '.vtex")';
            return { panel: p, label: make("Label", p, id + "Label") };
        }
        function paint(c, text) {
            if (c.text === text) return;
            if (!c.text || !text) c.panel.style.visibility = text ? "visible" : "collapse";
            if (text) c.label.text = text;
            c.text = text;
        }
        return function (s, runes, showRift, showBoss) {
            if (bridgeOn !== runes) {
                bridgeOn = runes; buffPeriod = -1;
                if (timers && ok(timers.root)) timers.root.SetHasClass("cm-hidden", !runes);
            }
            if (runes) {
                var old = timers;
                bridgeTick();
                if (timers && old !== timers) timers.root.SetHasClass("cm-hidden", false);
            }
            if (!showRift && riftAt) { riftAt = warnEnd = scanAt = 0; rift = null; }
            if (!showRift && !showBoss) {
                if (stripOn && ok(strip)) strip.SetHasClass("HudppTimesOff", true);
                stripOn = false;
                return;
            }
            if (!ok(strip) || !ok(riftCell.label) || !ok(bossCell.label)) {
                var c = find("minimap_container");
                if (!ok(c)) return;
                strip = make("Panel", c, "HudppTimes");
                stripOn = false;
                riftCell = cell("HudppTime0", "minimap_icon_koth_png");
                bossCell = cell("HudppTime1", "super_neutral_marker_psd");
            }
            if (!stripOn) { strip.SetHasClass("HudppTimesOff", false); stripOn = true; }
            paint(riftCell, showRift ? riftText(s) : "");
            paint(bossCell, showBoss ? bossText(s) : "");
        };
    }

    var timerHud = null, timerClock = null, timerMask = -1, timerLang, lastMatchTime = -1;
    function timersTick() {
        var s = clockNow, v = cfg.vasu, mask = (v.mmRunes ? 1 : 0) | (v.mmRift ? 2 : 0) | (v.mmBoss ? 4 : 0);
        if (timerClock === s && timerMask === mask && timerLang === v.lang) return;
        var reset = timerClock !== null && (s < timerClock || s - timerClock > 3);
        timerClock = s; timerMask = mask; timerLang = v.lang;
        // Rearm only for a new match, never for a momentarily missing clock.
        if (s !== null) {
            if (s < lastMatchTime - 30) sent = {};
            lastMatchTime = s;
        }
        var due = s + v.lead, voice = hasVoice && v.voice && due >= sounds[0][0] && due < sounds[sounds.length - 1][0] + 2;
        var active = s !== null && s >= 0 && (mask || voice) &&
            !hideoutNow() && !brawlNow() && !globalCls("connectedToHeroTesting") &&
            !globalCls("GameMode_StreetBrawl") && !globalCls("StreetBrawlInterstitial") && !globalCls("StreetBrawlBuyPhase");
        if (timerHud && (!active || !mask || reset)) {
            timerHud(0, false, false, false);
            timerHud = null;
        }
        if (!active) return;
        if (voice) reminders(due);
        if (!mask) return;
        if (!timerHud) timerHud = initMapTimers();
        timerHud(s, v.mmRunes, v.mmRift, v.mmBoss);
    }
