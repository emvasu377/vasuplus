    // Inside vasu. Both views read tickTimers' match clock and pickups. Only the
    // selected view draws timers, and reminders() owns all voice playback.
    function timersPage(b, u) {
        u = u || ui(b);
        function redraw() { $.Schedule(0.05, refreshPage); }
        section(b, tr("Таймеры на карте", "Minimap timers"));
        featRow(b, "timers", tr("Показывать таймеры", "Show timers"), "", redraw);
        u.keep("mmRound");
        segRow(b, tr("Вид таймеров", "Timer style"), "", [[false, "HUD++"], [true, tr("Круги CustomLock", "CustomLock badges")]],
            function () { return !!cfg.vasu.mmRound; }, function (v) { cfg.vasu.mmRound = v; }, redraw);
        featRow(b, "powerups", tr("Подобранные усиления", "Active powerups"),
            tr("Сколько ещё действует усиление у вас или союзника.", "Time left on your own and allied buffs."));
        if (cfg.vasu.mmRound) {
            toggleRow(b, tr("Подписи у значков", "Badge names"), "", function () { return cfg.rimNames; }, function (v) { cfg.rimNames = v; });
        }
        numRow(b, tr("Ближайшие события", "Upcoming events"), "", { min: 1, max: RIM_MAX, step: 1,
            get: rimShowN, set: function (v) { cfg.show = "n" + v; } });
        segRow(b, tr("Подсветка карты", "Minimap reminder"), tr("Периодически подсвечивать край карты.", "Light up the map rim periodically."),
            [[0, tr("Выкл.", "Off")], [15, "15 " + tr("с", "s")], [20, "20 " + tr("с", "s")], [30, "30 " + tr("с", "s")]],
            function () { return +cfg.ex.gl || 0; }, function (v) { cfg.ex.gl = v; xt.glAt = 0; });

        section(b, tr("Оповещения", "Alerts"));
        featRow(b, "warn", tr("Предупреждать заранее", "Timer warnings"), "", redraw);
        u.keep("mmNotice");
        if (cfg.warn) {
            var unit = tr(" с", " s");
            numRow(b, tr("За сколько секунд", "Warn before"), "", { min: 5, max: 180, step: 5, unit: unit, get: warnAtS,
                set: function (v) { cfg.warnAt = v; if (cfg.warnPulse > v) { cfg.warnPulse = v; redraw(); } } });
            numRow(b, tr("Повтор перед событием", "Alert again before event"), "", { min: 0, max: Math.min(60, warnAtS()), step: 1,
                unit: unit, zero: tr("Выкл.", "Off"), get: warnPulseS, set: function (v) { cfg.warnPulse = v; } });
            toggleRow(b, tr("Виджет оповещения", "Alert widget"), tr("Место и размер меняются в режиме перемещения.", "Move and resize it in the HUD editor."),
                function () { return cfg.vasu.mmNotice; }, function (v) { cfg.vasu.mmNotice = v; });
            toggleRow(b, tr("Звуковой сигнал", "Warning sound"), "", function () { return cfg.warnSnd; },
                function (v) { cfg.warnSnd = v; if (!v) warnStop(); redraw(); });
            numRow(b, tr("Длительность повтора", "Repeat for"), tr("Для виджета и сигнала.", "For the widget and sound."),
                { min: 0, max: 30, step: 1, unit: unit, zero: tr("Один раз", "Once"), get: warnRepS, set: function (v) { cfg.warnRep = v; } });
            if (cfg.warnSnd) {
                segRow(b, tr("Когда звучит", "Play sound"), "", [["both", tr("Оба раза", "Both")], ["warn", tr("Вначале", "First")], ["pulse", tr("В конце", "Last")]],
                    function () { return cfg.warnSndAt; }, function (v) { cfg.warnSndAt = v; });
                var c = row(b, tr("Сигнал", "Sound"), "");
                btn(c, warnDef()[1], function () {
                    cfg.warnSound = WARN_SOUNDS[(WARN_SOUNDS.indexOf(warnDef()) + 1) % WARN_SOUNDS.length][0];
                    changed(); warnPlay(true); redraw();
                }, { sound: "none" });
                btn(c, tr("Проверить", "Test"), function () { warnPlay(false, true); }, { sound: "none", ml: "6px" });
            }
        }
        section(b, tr("События", "Objectives"));
        cfg.sched.forEach(function (e) {
            if (!cfg.vasu.mmRound && (e.id === "powerups" || e.id === "rift")) {
                toggleRow(b, e.name, e.id === "powerups" ? tr("Отсчёт у каждого моста до появления усиления.", "Countdown at each bridge until its buff appears.")
                    : tr("Интервал появления и состояние разлома.", "Spawn window and live rift status."),
                    function () { return e.on; }, function (v) { e.on = v; });
            } else timerRow(b, e, false);
        });
    }

    function timersReset() {
        ["timers", "powerupTimer", "show", "rimNames", "warn", "warnAt", "warnPulse", "warnSnd", "warnSound", "warnRep", "warnSndAt"].forEach(function (k) { cfg[k] = DEF[k]; });
        cfg.ex.gl = DEF.ex.gl;
        cfg.sched = clone(DEF.sched).concat(cfg.sched.filter(function (e) { return e.src === "you"; }));
        warnStop();
    }

    // Keep the native minimap badges, never the detached board or its editor samples.
    WID.timers.on = WID.powerups.on = function () { return false; };

    var timerHud = null, timerAlert = null, timerPrev = {}, timerClock = null;
    var alertId = "vasuNotice";
    function noticeOn() { return cfg.timers && cfg.warn && cfg.vasu.mmNotice; }
    function noticeLabel(sl, k, name) {
        return txt(sl, esc(name), { width: "100%", fontSize: Math.round(16 * k) + "px", textAlign: "center",
            fontWeight: "bold", textOverflow: "shrink", color: T.accent });
    }
    widget({ id: alertId, name: tr("Оповещение таймера", "Timer alert"), menu: "vmap", sec: tr("Оповещения", "Alerts"),
        def: { a: "tl", x: 0.44, y: 0.19 }, merge: false, frame: "glass",
        on: noticeOn, setOn: function (v) { cfg.vasu.mmNotice = v; },
        width: function (k) { return Math.round(225 * k); },
        has: function () { return !!timerAlert && Date.now() < timerAlert.until; },
        sample: function (sl, x) { noticeLabel(sl, x.k, tr("Усиления на мостах", "Bridge buffs") + "  0:15"); }
    });

    function timersApply() {
        var style = cfg.vasu.mmRound ? "rim" : "board";
        cfg.dockStyle = style;
        if (timerHud && (cfg.vasu.mmRound || !cfg.timers)) timerHud.hide();
        if (!noticeOn() || timersApply.style !== style) timerAlert = null;
        if (!cfg.warn || !cfg.timers || timersApply.style !== style) {
            timerPrev = {};
            warnStop();
        }
        timersApply.style = style;
    }

    function timerWarnings(list, round) {
        var now = Date.now(), next = {}, names = [], due = null, sound = false;
        if (cfg.warn) list.forEach(function (e) {
            var prev = timerPrev[e.key], r = e.r;
            if (!(r > 0)) return;
            next[e.key] = r;
            if (!(prev > r && prev - r <= 3)) return;
            var stage = prev > warnPulseS() && r <= warnPulseS() ? 2 : prev > warnAtS() && r <= warnAtS() ? 1 : 0;
            if (!stage) return;
            // CustomLock's paintTile already plays the sound on round badges.
            if (!round && warnSndFor(stage)) sound = true;
            if (due === null || r < due) { names = []; due = r; }
            if (r === due) names.push(e.name);
        });
        if (sound) warnTimer();
        timerPrev = next;
        if (!noticeOn()) { timerAlert = null; return; }
        if (names.length) {
            var title = names[0] + (names.length > 1 ? " +" + (names.length - 1) : "");
            timerAlert = { name: title, at: clockNow + due, until: now + Math.max(2, warnRepS()) * 1000 };
        }
        var a = timerAlert;
        if (!a || now >= a.until || a.at < clockNow) { timerAlert = null; return; }
        var sl = liveSlot(alertId);
        if (!sl) return;
        if (!valid(sl._notice)) sl._notice = noticeLabel(sl, wk(alertId), "");
        sl._notice.text = esc(a.name) + "  " + fmt(a.at - clockNow);
        sl._notice.style.opacity = Math.floor(now / 500) % 2 ? "0.65" : "1";
    }

    function initMapTimers() {
        var ok = valid, find = byId, bridgeOn = false, strip = null, cells = [];
        function make(type, parent, id) {
            var p = parent.FindChildTraverse(id);
            return ok(p) ? p : $.CreatePanel(type, parent, id, { hittest: "false", hittestchildren: "false" });
        }
        function gameSec() { return clockNow; }
        function has(p, classes) { return classes.some(function (c) { return p.BHasClass(c); }); }

        // clean_minimap.js, from "var timers = null, spawners" to "var urn = null".
        __BRIDGE__

        // HUD++ riftTick, with the window drawn on the minimap instead of under
        // the enemy score. The map button gives the actual 20-second warning.
        var riftAt = 0, mode = "", warnAt = 0, button = null, scanAt = 0;
        function resetRift() {
            riftAt = scanAt = 0;
            mode = "";
            button = null;
        }
        function riftTime(s) {
            var first = 740, every = 420, jitter = 60, warn = 20;
            if (!riftAt) riftAt = first + Math.max(0, Math.floor((s - first) / every)) * every;
            if (!ok(button) && s >= riftAt - jitter - warn - 10 && Date.now() >= scanAt) {
                scanAt = Date.now() + 2000;
                var m = find("hud_minimap"), list = ok(m) ? m.FindChildrenWithClassTraverse("capture_point") || [] : [];
                button = list.filter(function (p) { return ok(p) && p.BHasClass("map_button"); })[0];
            }
            var state = !ok(button) ? "idle" : button.BHasClass("koth_warning") ? "warning" : button.BHasClass("active") ? "active" : "idle";
            if (state === "warning" && mode !== state) warnAt = s;
            if (state === "idle" && ((mode && mode !== state) || s > riftAt + jitter)) {
                riftAt += every;
                button = null;
            }
            mode = state;
            var left = warn - (s - warnAt);
            if (mode === "active" || (mode === "warning" && left <= 0)) return { r: 0, text: tr("Активен", "Active") };
            if (mode === "warning") return { r: left, text: fmt(left) };
            var start = Math.max(0, riftAt - jitter - s);
            return { r: start, text: fmt(start) + "–" + fmt(riftAt + jitter - s) };
        }
        function draw(list) {
            if (!ok(strip)) {
                var c = find("minimap_container");
                if (!ok(c)) return;
                strip = make("Panel", c, "HudppTimes");
                cells = [];
            }
            strip.SetHasClass("HudppTimesOff", !list.length);
            for (var i = 0; i < Math.max(cells.length, list.length); i++) {
                var cell = cells[i], e = list[i];
                if (!cell || !ok(cell.panel) || !ok(cell.icon) || !ok(cell.label)) {
                    var p = make("Panel", strip, "HudppTime" + i);
                    p.AddClass("HudppTime");
                    cell = cells[i] = { panel: p, icon: make("Panel", p, p.id + "Icon"), label: make("Label", p, p.id + "Label") };
                    cell.icon.AddClass("HudppTimeIcon");
                }
                cell.panel.style.visibility = e ? "visible" : "collapse";
                if (!e) continue;
                if (cell.key !== e.key) {
                    cell.key = e.key;
                    cell.icon.style.backgroundImage = 'url("' + iconUrl(e.icon) + '")';
                    cell.icon.style.washColor = e.wash || "#FFFFFF";
                }
                var text = e.text || fmt(e.r);
                if (cell.label.text !== text) cell.label.text = text;
                cell.panel.SetHasClass("yellow", cfg.warn && e.r <= warnAtS());
                cell.panel.SetHasClass("red", e.r === 0 || (cfg.warn && e.r <= warnPulseS()));
            }
        }
        function bridge(show) {
            if (bridgeOn !== show) buffPeriod = -1;
            bridgeOn = show;
            if (show) bridgeTick();
            if (timers && ok(timers.root)) timers.root.SetHasClass("cm-hidden", !show);
        }
        function hide() {
            bridge(false);
            if (ok(strip)) strip.SetHasClass("HudppTimesOff", true);
            resetRift();
        }
        function update(list) {
            var buff = null, rift = false, s = clockNow;
            cfg.sched.forEach(function (e) {
                if (!e.on) return;
                if (e.id === "powerups") { buff = e; return; }
                var t;
                if (e.id === "rift") {
                    rift = true;
                    t = riftTime(s);
                } else t = { r: schedRemain(e, s) };
                if (t.r === null) return;
                t.key = "t" + e.id;
                t.name = e.name;
                t.icon = e.icon;
                list.push(t);
            });
            if (!rift) resetRift();
            list.sort(function (a, b) { return a.r - b.r; });
            list = list.slice(0, rimShowN());
            draw(list);
            // readBars runs every second even when tickUlt clears its own list.
            var allies = bars.filter(function (p) { return p.team === "TeamFriendly"; }).length;
            bridge(!!buff && !globalCls("connectedToHeroTesting") && bars.length === 12 && (!allies || allies === 6));
            if (bridgeOn && (!buffUp.left || !buffUp.right))
                list.push({ key: "tpowerups", name: buff.name, r: 300 - s % 300 });
            return list;
        }
        return { update: update, hide: hide };
    }

    function timersTick() {
        var s = clockNow, round = !!cfg.vasu.mmRound;
        // Layout imports can restore a dock style between periodic applyAll calls.
        if (cfg.dockStyle !== (round ? "rim" : "board")) {
            timersApply();
            rim.list = null;
        }
        var active = cfg.timers && s !== null && s >= 0 && !hideoutNow() && !brawlNow() &&
            !globalCls("GameMode_StreetBrawl") && !globalCls("StreetBrawlInterstitial") && !globalCls("StreetBrawlBuyPhase");
        if (!active || (timerClock !== null && (s < timerClock || s - timerClock > 3))) {
            if (timerHud) timerHud.hide();
            if (timerClock !== null) warnStop();
            timerAlert = timerClock = null;
            timerPrev = {};
            if (!active) { rim.list = null; return; }
        }
        timerClock = s;
        if (round) {
            timerWarnings(rim.list || [], true);
            return;
        }
        if (!timerHud) timerHud = initMapTimers();
        var buffs = [];
        if (cfg.powerupTimer) Object.keys(pw.active).forEach(function (key) {
            var a = pw.active[key], b = BUFFS[a.ty];
            if (b && a.end > s) buffs.push({ key: "buff_" + key, name: SIDES[a.side] + b.name, icon: b.icon, wash: b.col, r: a.end - s });
        });
        timerWarnings(timerHud.update(buffs), false);
    }
