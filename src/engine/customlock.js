// VASU+ pages inside CustomLock's own editor: its rows, palette, search, save queue and game clock.
// Everything HUD++ has and CustomLock lacks lives here; what CustomLock already does itself is only linked.
var vasu = (function () {
    "use strict";
    var ru = __VASU_RU__, hasVoice = __VASU_VOICE__, liveZoom = __VASU_ZOOM__;
    var last = {}, sent = {};
    var sounds = [
        [120, "tt_0200_small_camps", "2:00  Малые лагеря", "2:00  Small camps"],
        [180, "tt_0300_boxes_and_statues", "3:00  Ящики и статуи", "3:00  Boxes and statues"],
        [300, "tt_0500_bridge_melee_medium", "5:00  Руны на мостах и крипы ближнего боя", "5:00  Bridge buffs and melee troopers"],
        [480, "tt_0800_large_camps_and_sinners", "8:00  Большие лагеря и грешники", "8:00  Large camps and Sinners"]
    ];
    // number settings: lowest, highest, step
    var NUM = {
        camFov: [1.75, Math.max(2.5, DEF.vasu.camFov), 0.05], camZoom: [1, 3.5, 0.05],
        dmgMode: [0, 2, 1], dmgSize: [30, 300, 5], ammoCur: [50, 250, 10], ammoMax: [50, 250, 10], lead: [0, 60, 1], mmBar: [0, 3, 1],
        xStyle: [1, 29, 1], xDot: [2, 100, 2], xDotOp: [0, 100, 5], xDur: [0, 1, 0.01], xScale: [25, 150, 5], xGap: [0, 80, 1],
        xWidth: [1, 10, 1], xLength: [1, 40, 1], xBorder: [0, 10, 1], xOp: [0, 100, 5], xBorderOp: [0, 100, 5]
    };
    var HEX = ["mmF", "mmE", "xColor", "xBody", "xHead", "cT1", "cT2", "cB1", "cB2", "cLv", "cKs", "cSi", "cRl", "orbTint", "flashTint"];
    function tr(a, b) { return ru ? a : b; }
    function normal(s) {
        Object.keys(NUM).forEach(function (k) {
            var r = NUM[k], v = typeof s[k] === "number" && isFinite(s[k]) ? s[k] : DEF.vasu[k];
            s[k] = +(Math.max(r[0], Math.min(r[1], Math.round(v / r[2]) * r[2]))).toFixed(2);
        });
        HEX.forEach(function (k) { if (!/^#[0-9a-f]{6}$/i.test(s[k])) s[k] = DEF.vasu[k]; });
        if (!liveZoom) s.camZoom = DEF.vasu.camZoom;
        return s;
    }

    // ---- pages ----
    // rows for one page; every key a row edits is noted, so "Restore" puts back this page and nothing else
    function ui(b) {
        var s = normal(cfg.vasu), keys = [];
        function own(k) { keys.push(k); return k; }
        return {
            s: s,
            toggle: function (k, title, desc, redraw) {
                own(k);
                toggleRow(b, title, desc || "", function () { return cfg.vasu[k]; }, function (v) { cfg.vasu[k] = v; if (redraw) $.Schedule(0.05, refreshPage); });
            },
            slider: function (k, title, unit, desc, after) {
                own(k); var r = NUM[k];
                numRow(b, title, desc || "", { id: "vasu_" + k, min: r[0], max: r[1], step: r[2], unit: unit || "",
                    get: function () { return cfg.vasu[k]; }, set: function (v) { cfg.vasu[k] = v; if (after) after(); } });
            },
            pick: function (k, title, labels, desc) {
                own(k);
                segRow(b, title, desc || "", labels.map(function (l, i) { return [i, l]; }), function () { return cfg.vasu[k]; }, function (v) { cfg.vasu[k] = v; });
            },
            // game: "" is allowed and means the game's own colour
            colour: function (k, title, desc, game, after) {
                own(k);
                var id = "vasu_" + k, c = row(b, title, desc || "");
                if (game && cfg.vasu[k]) btn(c, tr("Как в игре", "Game colour"), function () { cfg.vasu[k] = ""; delete pickOpen[id]; if (after) after(); changed(); refreshPage(); }, { id: id + "_game" });
                var chip = colourChip(c, "cl_chip_" + id, pickOpen[id], function () { pickOpen[id] = !pickOpen[id]; refreshPage(); });
                chip._show(cfg.vasu[k]);
                if (!pickOpen[id]) { delete padKeep[id]; return; }
                colourPad(b, { id: id, quick: PICK_QUICK(), get: function () { return (cfg.vasu[k] || "#FFFFFF").toUpperCase(); },
                    set: function (hex) { cfg.vasu[k] = hex.slice(0, 7); chip._show(cfg.vasu[k]); if (after) after(); changed(); } });
            },
            keep: own,
            reset: function (extra) {
                hudReset(function () {
                    keys.forEach(function (k) { cfg.vasu[k] = clone(DEF.vasu[k]); });
                    if (extra) extra();
                    changed(); refreshPage();
                });
            }
        };
    }
    // a colour of one of CustomLock's groups: the game's own, ready swatches, or any colour from the palette
    var SWATCH = ["#FF8FB0", "#FFFFFF", "#5FE69E", "#5CC8FF", "#B98CFF", "#FFD24A", "#FF6A3D", "#FF3B3B"];
    function groupRow(b, gid, title, repaint) {
        var local = gid.indexOf("element_") === 0, id = (repaint ? "vasu_ctx_" : "vasu_g_") + gid;
        var c = row(b, title, ""), m = local ? (cfg.vasu[gid] ? "custom" : "game") : modeOf(gid);
        var mine = m === "custom" ? (local ? cfg.vasu[gid] : cfg.col[gid].c).slice(0, 7).toUpperCase() : "";
        function draw() { if (repaint) repaint(); else refreshPage(); }
        function update(mode, hex) {
            if (local) cfg.vasu[gid] = hex || "";
            else setCol(gid, mode, hex);
            changed();
        }
        function pick(mode, hex) { update(mode, hex); draw(); }
        function swatch(name, on, fill, fn) {
            var s = S($.CreatePanel("Button", c, id + "_" + name), { width: "28px", height: "28px", marginLeft: "2px", padding: "2px", borderRadius: "7px", border: "2px solid " + (on ? T.text : "#00000000"), verticalAlign: "center" });
            var f = box(s, fill); f.hittest = false;
            onClick(s, function () { sfx("click"); fn(); });
            return f;
        }
        var none = swatch("game", m === "game", { width: "100%", height: "100%", borderRadius: "10px", border: "2px solid " + T.muted }, function () { delete pickOpen[id]; pick("game"); });
        box(none, { width: "2px", height: "100%", horizontalAlign: "center", backgroundColor: T.muted, transform: "rotateZ( 45deg )" }).hittest = false;
        SWATCH.forEach(function (hex) { swatch(hex.slice(1), mine === hex, { width: "100%", height: "100%", borderRadius: "4px", backgroundColor: hex }, function () { pick("custom", hex); }); });
        swatch("own", !!mine && SWATCH.indexOf(mine) < 0, { width: "100%", height: "100%", borderRadius: "4px", backgroundColor: "gradient( linear, 0% 0%, 100% 100%, from( #ff3b3b ), color-stop( 0.35, #ffd24a ), color-stop( 0.65, #5cc8ff ), to( #b98cff ) )" },
               function () { pickOpen[id] = !pickOpen[id]; draw(); });
        if (!pickOpen[id]) { delete padKeep[id]; return; }
        colourPad(b, { id: id, quick: PICK_QUICK(), get: function () { return (mine || (local ? "#FFFFFF" : groupColour(gid))).slice(0, 7).toUpperCase(); },
            set: function (hex) { update("custom", hex.slice(0, 7)); } });
    }
    var groupMap = {
        g_abilities: ["abilities", "pips"], g_items: ["actives"], g_active: ["actives"],
        g_minimap: ["minimap", "minimaploc"], g_health: ["health", "stamina"], hpbar: ["health"],
        g_souls: ["souls"], g_chat: ["chat"], g_feed: ["killfeed"]
    };
    var localElements = ["g_stats", "g_damage", "music", "itemcd"];
    localElements.forEach(function (id) { HEX.push("element_" + id); });
    function elementColours(menu, key, ids) {
        function redraw() {
            if (valid(menu) && ed.menu === menu && ed.menuKey === key) openMenu(key);
        }
        var shown = {};
        ids.forEach(function (id) {
            (groupMap[id] || []).forEach(function (gid) {
                if (shown[gid] || !GROUP[gid]) return;
                shown[gid] = true;
                groupRow(menu, gid, GROUP[gid].label, redraw);
            });
            if (localElements.indexOf(id) >= 0)
                groupRow(menu, "element_" + id, WID[id].name, redraw);
        });
    }
    var elementKeys = localElements.map(function (id) { return "element_" + id; });
    var elementSets = {};
    function elementTints(s) {
        for (var i = 0; i < localElements.length; i++) {
            var id = localElements[i], key = elementKeys[i], v = s[key], old = elementSets[key];
            if (!v && !old) continue;
            var w = WID[id], ps = v && w && w.game ? gpPanels(w) : null;
            if (!ps) {
                var slot = v && w && ws[id] && ws[id].slot;
                if (!ok(slot)) slot = null;
                if (old && old.v === v && (old.ps[0] || null) === slot) continue;
                ps = slot ? [slot] : [];
            }
            var n = ps.length, j = 0;
            if (old && old.v === v && old.ps.length === n) {
                while (j < n && old.ps[j] === ps[j] && ok(ps[j])) j++;
                if (j === n) continue;
            }
            // Editor scans may return several live copies, in a different order.
            var list = [];
            for (j = 0; j < n; j++) if (ok(ps[j])) list.push([ps[j], "washColor", v, "#FFFFFF"]);
            styleList(key, list);
            if (v) elementSets[key] = { v: v, ps: ps.slice() }; else delete elementSets[key];
        }
    }
    var pages = {
        vhud: function (b) {
            section(b, tr("Бой", "Combat"), true);
            featRow(b, "itemcd", tr("Предметы под прицелом", "Items under crosshair"));
            function items(v) { cfg.itemcd.which = v; cfg.itemcd.passive = v !== "act"; icReset(); ic.items = []; rebuildHud(); }
            segRow(b, tr("Показывать", "Show"), "", [
                ["both", tr("Все", "Both")], ["act", tr("Активные", "Active")], ["pas", tr("Пассивные", "Passive")]
            ], icWhich, items);
            toggleRow(b, tr("В одном ряду с эффектами", "Merge with status effects"),
                tr("Перетаскивание отделяет предметы от ряда.", "Dragging detaches the items from this row."),
                function () { return !!cfg.itemcd.merge; }, function (v) {
                    cfg.itemcd.merge = v; icReset(); ic.wasMerged = null; if (!v) icUnmerge(); rebuildHud(); rehud();
                });
            toggleRow(b, tr("Только на перезарядке", "Only on cooldown"), "",
                function () { return cfg.itemcd.mode !== "all"; }, function (v) { cfg.itemcd.mode = v ? "cool" : "all"; icReset(); rebuildHud(); });
            ["abtime", "abil", "cstats"].forEach(function (id) { featRow(b, id); });
            section(b, tr("Бой и экран смерти", "Fight and death screen"));
            ["feed", "death", "eta"].forEach(function (id) { featRow(b, id); });
            section(b, tr("Игра", "Game"));
            ["party", "voice", "focus", "dim", "plain"].forEach(function (id) { featRow(b, id); });
            ui(b).reset(function () {
                ["on","mode","merge","which","passive"].forEach(function (k) { cfg.itemcd[k] = DEF.itemcd[k]; });
                icReset(); ic.items = []; ic.wasMerged = null; icUnmerge();
                cfg.ui.partyLane = DEF.ui.partyLane;
                ["focus","compactStats","compactFeed","deadDim"].forEach(function (k) { cfg[k] = DEF[k]; });
                ["ab","tm","die","eta","vb","plain"].forEach(function (k) { cfg.ex[k] = DEF.ex[k]; });
                xDrop(); resetFeed(); tickPlain(); rebuildHud(); rehud();
            });
        },
        vtop: function (b) {
            var u = ui(b);
            section(b, tr("Верхняя панель", "Top bar"), true);
            u.toggle("names", tr("Имена игроков", "Player names"), tr("Имена над портретами героев.", "Names above the hero portraits."));
            u.toggle("buys", tr("Покупки игроков", "Purchase popups"), tr("Только что купленные предметы под портретом.", "Items a player just bought, under their portrait."));
            u.toggle("missing", tr("Затемнять пропавших", "Fade missing heroes"), tr("Герои, которых не видно на карте, тускнеют.", "Heroes not seen on the map fade in the top bar."));
            ["ult", "lead", "tbchat"].forEach(function (id) { featRow(b, id); });
            u.reset(function () {
                cfg.ovl.lead = DEF.ovl.lead;
                if (cfg.fade) delete cfg.fade.TopBarChat;
                setFeature("ult", DEF.ultT);
            });
        },
        vmap: function (b) {
            var u = ui(b);
            section(b, tr("Герои на миникарте", "Heroes on the minimap"), true);
            u.toggle("rings", tr("Здоровье героев", "Hero health"), tr("Полоска здоровья на значках героев.", "A health bar on the hero icons."));
            u.pick("mmBar", tr("Толщина полоски", "Bar style"), ru ? ["Тонкая", "Обычная", "Толстая", "Круглая"] : ["Thin", "Normal", "Thick", "Round"]);
            u.colour("mmF", tr("Цвет союзников", "Ally colour"));
            u.colour("mmE", tr("Цвет врагов", "Enemy colour"));
            u.toggle("mmult", tr("Готовность ульты", "Ult status"), tr("Точка на значке: белая — готова, чёрная — нет.", "A dot on the icon: white is ready, black is not."));
            section(b, tr("Карта", "Map"), false, tr("Размер и место карты меняются мышью прямо в этом режиме: потяните её на экране.", "To move or resize the map, drag it on the screen in this mode."));
            u.toggle("mmClean", tr("Упрощённая миникарта", "Simplified minimap"), tr("Без подложки, рамки и конусов обзора.", "No backing, frame or view cones."));
            featRow(b, "bats", tr("Лечебные закуски на карте", "Healing snacks on the map"));
            timersPage(b, u);
            u.reset();
        },
        vxh: function (b) {
            var u = ui(b), s = u.s;
            function live() { demo(cfg.vasu.xh ? 1 : 0); preview(); }
            section(b, tr("Свой прицел", "Custom crosshair"), true);
            u.toggle("xh", tr("Прицел-картинка", "Picture crosshair"), tr("Прицел и отметки HUD++ вместо игровых. Выключен — обычный прицел игры.", "HUD++ crosshair and hit marks instead of the game's. Off: the game's own crosshair."), true);
            // how it looks: at rest, on a body hit, on a headshot
            var stage = cardBox(b, { flowChildren: "right", padding: "14px 18px" }), shots = [];
            [tr("Обычный", "At rest"), tr("В тело", "Body shot"), tr("В голову", "Headshot")].forEach(function (name, i) {
                var col = box(stage, { width: "33.3%", flowChildren: "down" });
                var scene = box(col, { width: "150px", height: "150px", horizontalAlign: "center", backgroundColor: XH_SCENE, borderRadius: T.radS, overflow: "clip" });
                scene.hittest = false;
                note(col, name, { horizontalAlign: "center", marginTop: "6px" });
                shots.push([xhMake(scene, scene), i]);
            });
            function preview() { shots.forEach(function (q) { if (ok(q[0].dot)) xhPaint(q[0], cfg.vasu, q[1]); }); }
            preview();
            section(b, tr("Вид", "Style"));
            u.keep("xStyle");
            var grid = cardBox(b, { padding: "12px 14px" }), line = null;      // rows by hand: a wrapping box keeps the height of one row
            for (var n = 1; n <= 29; n++) (function (n) {
                var on = s.xStyle === n;
                if (n % 9 === 1) line = box(grid, { flowChildren: "right" });
                var c = S($.CreatePanel("Button", line, "vasu_xs_" + n), { width: "58px", height: "58px", margin: "4px", borderRadius: T.radS, backgroundColor: on ? T.sel : T.ctl, border: (on ? "2px solid " + T.accent : "1px solid " + T.line) });
                box(c, { width: "44px", height: "44px", horizontalAlign: "center", verticalAlign: "center", backgroundImage: xhImage(n), backgroundSize: "100% 100%" }).hittest = false;
                c.SetPanelEvent("onmouseover", function () { sfx("hover"); });
                onClick(c, function () { sfx("click"); cfg.vasu.xStyle = n; changed(); refreshPage(); });
            })(n);
            u.slider("xDot", tr("Размер", "Size"), "px", "", live);
            u.slider("xDotOp", tr("Непрозрачность", "Opacity"), "%", "", live);
            u.colour("xColor", tr("Цвет", "Colour"), "", false, live);
            hitRows(b, u, preview);
            u.slider("xDur", tr("Длительность", "Duration"), tr(" с", " s"));
            u.toggle("xFlash", tr("Вспышка прицела", "Hit flash"), tr("Прицел вспыхивает цветом попадания.", "The crosshair flashes in the hit colour."), true);
            u.toggle("xLines", tr("Линии попадания", "Hit marker lines"), tr("Четыре штриха вокруг прицела.", "Four marks round the crosshair."), true);
            if (s.xLines) {
                u.toggle("xGlow", tr("Свечение в голову", "Headshot glow"), tr("Красное свечение линий при попадании в голову.", "The lines glow red on a headshot."), true);
                u.slider("xLength", tr("Длина", "Length"), "px", "", live);
                u.slider("xWidth", tr("Толщина", "Width"), "px", "", live);
                u.slider("xGap", tr("Зазор", "Gap"), "px", "", live);
                u.slider("xScale", tr("Масштаб", "Scale"), "%", "", live);
                u.slider("xOp", tr("Непрозрачность линий", "Line opacity"), "%", "", live);
                u.slider("xBorder", tr("Обводка", "Border"), "px", "", live);
                u.slider("xBorderOp", tr("Непрозрачность обводки", "Border opacity"), "%", "", live);
            } else ["xGlow", "xLength", "xWidth", "xGap", "xScale", "xOp", "xBorder", "xBorderOp"].forEach(u.keep);
            u.reset();
        },
        vdmg: function (b) {
            var u = ui(b);
            section(b, tr("Цифры урона", "Damage numbers"), true);
            u.pick("dmgMode", tr("Показывать", "Show"), ru ? ["За удар", "Сумму", "Скрыть"] : ["Hits", "Total", "Hidden"]);
            u.slider("dmgSize", tr("Размер", "Size"), "%");
            u.toggle("dmgStill", tr("Без анимации", "No animation"), tr("Цифры появляются сразу.", "Numbers appear at once, without the pop."));
            section(b, tr("Патроны", "Ammo"));
            u.slider("ammoCur", tr("Остаток", "Current"), "%");
            u.slider("ammoMax", tr("Магазин", "Magazine"), "%");
            u.reset();
        },
        vcam: function (b) {
            var u = ui(b);
            section(b, tr("Камера", "Camera"), true);
            u.slider("camFov", tr("Поле зрения", "Field of view"), "", tr("1.75 — стандарт игры.", "1.75 is the game's own."));
            if (liveZoom) u.slider("camZoom", tr("Зум ульты Виндикты", "Vindicta ult zoom"), "", tr("3.5 — стандарт игры.", "3.5 is the game's own."));
            u.reset();
        },
        vcol: function (b) {
            var u = ui(b), gids = [];
            function group(gid, title) { gids.push(gid); groupRow(b, gid, title); }
            section(b, tr("Способности и предметы", "Abilities and items"), true, tr("Перечёркнутый круг — как в игре.", "The crossed circle is the game's own colour."));
            group("abilities", tr("Способности", "Abilities"));
            group("pips", tr("Прокачка способностей", "Ability upgrades"));
            group("actives", tr("Активные предметы", "Active items"));
            section(b, tr("Игрок и ресурсы", "Player and resources"));
            group("stamina", tr("Полоска стамины", "Stamina bar"));
            group("ammo", tr("Патроны", "Ammo"));
            group("health", tr("Полоска здоровья", "Health bar"));
            group("souls", tr("Счётчик душ", "Soul counter"));
            u.colour("cLv", tr("Колба уровня", "Level jar"), "", true);
            hitRows(b, u);
            effectRows(b, u);
            section(b, tr("Команды на верхней панели", "Teams on the top bar"));
            u.colour("cT1", tr("Плашки слева", "Left team plates"), "", true);
            u.colour("cT2", tr("Плашки справа", "Right team plates"), "", true);
            u.colour("cB1", tr("Портреты слева", "Left team portraits"), "", true);
            u.colour("cB2", tr("Портреты справа", "Right team portraits"), "", true);
            section(b, tr("Игрок", "Player"));
            u.colour("cKs", tr("Серия убийств", "Killstreak"), tr("Огонь у портрета и надпись.", "The flame by the portrait and the text."), true);
            u.colour("cSi", tr("Значки под прицелом", "Status icons"), tr("Парирование, прыжок и рывок на перезарядке.", "Parry, jump and dash while they recharge."), true);
            u.colour("cRl", tr("Кольцо перезарядки", "Reload ring"), "", true);
            u.reset(function () { var d = colDefaults(); gids.forEach(function (g) { cfg.col[g] = d[g]; partCache[g] = null; delete pickOpen["vasu_g_" + g]; }); });
        },
        vvoice: function (b) {
            if (!hasVoice) {
                section(b, tr("Голосовые напоминания", "Voice reminders"), true,
                    tr("Включи озвучку таймеров в VASU+ и примени настройки.", "Enable timer voice reminders in VASU+ and apply the settings."));
                return;
            }
            var u = ui(b);
            section(b, tr("Голосовые напоминания", "Voice reminders"), true, tr("Голос заранее говорит, что появится на карте.", "A voice tells you what is about to appear on the map."));
            u.toggle("voice", tr("Включить голос", "Voice on"));
            u.slider("lead", tr("Заранее", "Lead time"), tr(" с", " s"));
            sounds.forEach(function (a) { u.toggle("v" + a[0], tr(a[2], a[3])); });
            u.reset();
        }
    };

    function hitRows(b, u, preview) {
        section(b, tr("Цвет попаданий", "Hit colours"), false, tr("Общие цвета для обычного прицела и прицела HUD++.", "Shared by the game and HUD++ crosshairs."));
        u.toggle("hitTint", tr("Свои цвета штатных отметок", "Custom colours for game hit markers"), tr("Выбор цвета включает эту настройку.", "Choosing a colour enables this option."));
        function shot(n) {
            return function () {
                cfg.vasu.hitTint = true;
                if (cfg.vasu.xh) demo(n);
                if (preview) preview();
            };
        }
        u.colour("xBody", tr("Попадание в тело", "Body shot"), "", false, shot(1));
        u.colour("xHead", tr("Попадание в голову", "Headshot"), "", false, shot(2));
    }

    // Game world particles and Hit Flash are VPK resources. Send an explicit,
    // strictly typed request to the desktop app; no file access from Panorama.
    function effectRows(b, u) {
        section(b, tr("Эффекты в мире", "World effects"), false,
            tr("Выбери цвета и нажми «Передать». После выхода из игры нажми «Применить» в VASU+ до следующего запуска Deadlock.",
               "Choose colours and press Send. Exit Deadlock, then press Apply in VASU+ before starting the game again."));
        u.colour("orbTint", tr("Души за мобов", "Trooper soul orbs"), tr("Летящие и выпавшие сферы.", "Airborne and dropped orbs."), true);
        u.colour("flashTint", tr("Вспышка на враге", "Enemy hit flash"), tr("Цвет модели при попадании. Нужен включённый VASU+ Hit Flash.", "Model flash on hit. Requires VASU+ Hit Flash."), true);
        btn(row(b, tr("Цвета эффектов", "Effect colours"), tr("Только сферы и вспышка", "Orbs and flash only")), tr("Передать", "Send"), function () {
            var s = normal(cfg.vasu);
            $.Msg("[VASU+ Effects] " + Date.now() + " " + (s.orbTint || "-") + " " + (s.flashTint || "-"));
            toast(tr("После выхода из игры нажми «Применить» в VASU+.", "Exit the game and press Apply in VASU+."));
        }, { id: "vasu_effects" });
    }

    // ---- picture crosshair and hit marks ----
    function ok(p) { return valid(p); }
    function xhImage(n) { return 'url("s2r://panorama/images/crosshair/styles/style_' + (n < 10 ? "0" : "") + n + '.vtex")'; }
    function mk(par, id, cls, css) {
        var p = $.CreatePanel("Panel", par, id); p.hittest = false;
        cls.split(" ").forEach(function (c) { if (c) p.AddClass(c); });
        return S(p, css);
    }
    // the same panels HUD++ keeps in its own copy of element_gun; the stylesheet there shows them on a hit
    function xhMake(gun, hits) {
        var mid = { horizontalAlign: "center_nopixelsnap", verticalAlign: "center_nopixelsnap", overflow: "noclip" }, pic = Object.assign({ backgroundSize: "100% 100%", textureSampling: "point" }, mid);
        var x = { dot: mk(gun, "HudppXhDot", "dot_bits", pic), box: mk(hits, "HudppXhBox", "", mid), marks: [], body: [], head: [] };
        [["TL", "left", "top", 45], ["TR", "right", "top", -45], ["BL", "left", "bottom", -45], ["BR", "right", "bottom", 45]].forEach(function (a) {
            var at = mk(x.box, "", "HudppXhAnchor HudppXh" + a[0], { width: "40px", height: "40px", overflow: "noclip", horizontalAlign: a[1], verticalAlign: a[2] });
            var m = mk(at, "", "HudppXhMark", Object.assign({ width: "fit-children", height: "fit-children", transform: "rotateZ(" + a[3] + "deg)" }, mid));
            x.marks.push(m);
            x.body.push(mk(m, "", "HudppXhLayer HudppXhBody", {}));
            x.head.push(mk(m, "", "HudppXhLayer HudppXhHead", {}));
        });
        x.flash = mk(hits, "HudppXhFlash", "", pic); x.crit = mk(hits, "HudppXhFlashCrit", "", pic);
        return x;
    }
    function alpha(pct) { var h = Math.round(pct * 2.55).toString(16); return h.length < 2 ? "0" + h : h; }
    // state: undefined = on the HUD (the stylesheet shows and hides), 0 at rest, 1 body, 2 head = a still picture
    function xhPaint(x, s, state) {
        var px = s.xDot + "px", still = state !== undefined, img = xhImage(s.xStyle), side = (40 + 2 * s.xGap) + "px";
        S(x.dot, { width: px, height: px, backgroundImage: img, washColor: s.xColor, opacity: String(still || s.xh ? s.xDotOp / 100 : 0) });
        S(x.flash, { width: px, height: px, backgroundImage: img, washColor: s.xBody });
        S(x.crit, { width: px, height: px, backgroundImage: img, washColor: s.xHead });
        S(x.box, { width: side, height: side, preTransformScale2d: String(s.xScale / 100) });
        x.marks.forEach(function (m) { S(m, { padding: s.xBorder + "px", border: s.xBorder + "px solid #000000" + alpha(s.xBorderOp) }); });
        x.body.concat(x.head).forEach(function (l, i) { S(l, { width: s.xLength + "px", height: s.xWidth + "px", backgroundColor: "#ffffff" + alpha(s.xOp), washColor: i < 4 ? s.xBody : s.xHead }); });
        if (!still) return;
        x.flash.visible = s.xFlash && state === 1; x.crit.visible = s.xFlash && state === 2; x.box.visible = s.xLines && state > 0;
        x.body.forEach(function (l) { l.visible = state === 1; });
        x.head.forEach(function (l) { l.visible = state === 2; });
        x.marks.forEach(function (m) { S(m, { boxShadow: "0px 0px " + (state === 2 && s.xGlow ? "10px red" : "0px #00000000") }); });
    }
    var xh = null, xhAt = 0, xhSig = "", demoTok = 0;
    // Keep the game's timing, transforms and any installed hit-marker geometry.
    // Source 2 switches the children on the same frame as the shot, even for short flashes.
    // Cache stable subtrees only. Never cache cooldowns, colours or visibility.
    var paintNodes = {};
    function paintChildren(key, parent, cls, rescan) {
        if (!ok(parent)) return [];
        var c = paintNodes[key], now = Date.now(), n = parent.GetChildCount ? parent.GetChildCount() : 0;
        if (c && c.parent === parent && c.n === n && c.list.every(ok) &&
            (c.list.length && !rescan || now < c.retry)) return c.list;
        var list = byClass(parent, cls);
        paintNodes[key] = {parent: parent, n: n, list: list, retry: now + (list.length && rescan || 2000)};
        return list;
    }
    function nativeHits(s) {
        var on = !!s.hitTint && !s.xh;
        if (HUD_P.BHasClass("VasuHitTint") !== on) HUD_P.SetHasClass("VasuHitTint", on);
        if (!on) return;
        var root = byId("hit_markers");
        if (!ok(root)) return;
        paintChildren("hits", root, "hit_marker").forEach(function (p) {
            function layer(cls, hex) {
                var v = p.FindChildTraverse(cls);
                if (!ok(v)) v = mk(p, cls, cls, {});
                if (v._vasuTint !== hex) { v.style.backgroundColor = hex; v._vasuTint = hex; }
            }
            layer("VasuHitBody", s.xBody);
            layer("VasuHitHead", s.xHead);
        });
    }
    function xhLive(s) {
        nativeHits(s);
        if (!s.xh && !xh) return;
        if (!xh || !ok(xh.dot) || !ok(xh.box)) {                       // the game makes the gun panel again with each hero
            xh = null; xhSig = "";
            if (!s.xh || Date.now() - xhAt < 1000) return;
            xhAt = Date.now();
            var gun = byClass(HUD_P, "ability_element_gun")[0], hits = ok(gun) ? gun.FindChildTraverse("hit_markers") : null;
            if (!ok(hits)) return;
            ["HudppXhDot", "HudppXhBox", "HudppXhFlash", "HudppXhFlashCrit"].forEach(function (id) { var old = gun.FindChildTraverse(id); if (ok(old)) old.DeleteAsync(0); });
            xh = xhMake(gun, hits);
        }
        var sig = [s.xh, s.xStyle, s.xDot, s.xDotOp, s.xColor, s.xBody, s.xHead, s.xScale, s.xGap, s.xWidth, s.xLength, s.xBorder, s.xOp, s.xBorderOp].join();
        if (sig !== xhSig) { xhSig = sig; xhPaint(xh, s); }
    }
    // a hit shown for a moment on the real crosshair while its settings change
    function demo(kind) {
        if (!IN_HUD || !ok(HUD_P)) return;
        var my = ++demoTok;
        HUD_P.SetHasClass("HudppXDemo", kind > 0); HUD_P.SetHasClass("HudppXDemoHead", kind === 2);
        if (kind) $.Schedule(1.5, function () { if (my === demoTok) demo(0); });
    }

    // ---- colours CustomLock has no group for ----
    function rgb(hex) { return [1, 3, 5].map(function (i) { return parseInt(hex.substr(i, 2), 16); }); }
    function lighter(hex, k) { return "#" + rgb(hex).map(function (v) { var h = Math.round(v + (255 - v) * k).toString(16); return h.length < 2 ? "0" + h : h; }).join(""); }
    // the flame is a green particle picture: turned to the hue, or left grey for a colour with none
    function flame(hex) {
        var c = rgb(hex), mx = Math.max.apply(null, c), d = mx - Math.min.apply(null, c);
        if (d < 40) return ["0deg", "0", (0.3 + 1.2 * mx / 255).toFixed(2)];
        var h = 60 * (mx === c[0] ? ((c[1] - c[2]) / d + 6) % 6 : mx === c[1] ? (c[2] - c[0]) / d + 2 : (c[0] - c[1]) / d + 4);
        return [Math.round(h + 202) % 360 + "deg", "1", "1"];
    }
    // Use CustomLock's own record so a cleared style or a replacement can be repainted.
    function tint(tag, p, key, v, neutral) {
        tag = "vasu_" + tag;
        var t = touched[tag];
        if (!v || !p) {
            if (t) {
                if (ok(t.p)) setStyle(t.p, key, null, tag, neutral);
                else delete touched[tag];
            }
        } else if (!t || t.p !== p || t.v !== v || t.key !== key) setStyle(p, key, v, tag, neutral);
    }

    // Keep live cards while tickUlt has emptied its own list. Reuse its scan when available.
    var cards = [], cardIndex = {}, cardSource, streak = {};
    function cardList() {
        var list = ultFind();
        if (list === cardSource && list.length === cardList.count) return;
        cardSource = list; cardList.count = list.length;
        for (var i = 0; i < list.length; i++) {
            var p = list[i].pl;
            if (!ok(p)) continue;
            var id = pidOf(p);
            if (!cardIndex[id]) {
                var e = { card: p, id: id, parts: {} };
                cards.push(e); cardIndex[id] = e;
            }
        }
    }
    function cardPart(e, cls, root, named) {
        var p = e.parts[cls];
        if (!ok(p)) p = e.parts[cls] = !root ? null : named ? root.FindChildTraverse(cls) : byClass(root, cls)[0];
        if (p) e.live.push(p); else e.missing = true;
        return p;
    }
    function paintCard(e, s, now) {
        var card = e.card, i = e.id, team = s && (s.cT1 || s.cT2 || s.cB1 || s.cB2) ? teamOf(card) : "";
        var plate = team === "team1" ? s.cT1 : team === "team2" ? s.cT2 : "";
        var coin = team === "team1" ? s.cB1 : team === "team2" ? s.cB2 : "";
        var ks = s && s.cKs, kill = !!(plate || ks) && card.BHasClass("KillStreak"), hot = kill && ks;
        var dead = !!(coin || hot) && card.BHasClass("Dead"), low = !!coin && card.BHasClass("healthLow");
        if (s && e.plate === plate && e.coin === coin && e.ks === ks && e.kill === kill &&
            e.dead === dead && e.low === low && (!e.missing || now < e.retry) && e.live.every(ok)) return;

        e.live = []; e.missing = false;
        var bg = !dead && (hot || coin) && cardPart(e, "HeroContentsCoinBackground", card);
        var souls = hot ? streak.plate : kill ? "" : plate;
        tint("souls" + i, souls && cardPart(e, "SoulsValueContainer", card), "backgroundColor", souls);
        tint("coin" + i, bg, "washColor", dead ? "" : hot ? streak.coin : coin);
        tint("coinLit" + i, bg, "brightness", coin && !dead ? "1.2" : "", "1");
        tint("rim" + i, coin && cardPart(e, "HeroContentsCoinInnerBorder", card), "washColor", coin);
        tint("face" + i, coin && !low && cardPart(e, "HeroImageBackground", card), "backgroundColor", low ? "" : coin);
        if (ks || e.ks) {
            var fire = ks && cardPart(e, "KillStreakParticlePanel", card, true);
            var label = ks && cardPart(e, "KillStreakText", card, true);
            tint("fireHue" + i, fire, "hueRotation", ks && streak.f[0], "0deg");
            tint("fireSat" + i, fire, "saturation", ks && streak.f[1], "1");
            tint("fireLit" + i, fire, "brightness", ks && streak.f[2], "1");
            tint("KillStreakNum" + i, label && cardPart(e, "KillStreakNum", label), "color", ks);
            tint("KillStreakLabel" + i, label && cardPart(e, "KillStreakLabel", label), "color", ks);
        }
        e.plate = plate; e.coin = coin; e.ks = ks; e.kill = kill; e.dead = dead; e.low = low;
        e.retry = now + 1000;
    }
    var scores = [];
    function scoreColours(a, b) {
        if (!a && !b && !scores.length) return;
        // One search for both teams, including hidden copies. Track by panel, never by position.
        var next = a || b ? paintChildren("scores", byId("TopBar"), "ScoreBG", 5000) : [];
        var i, p;
        if (next !== scores) {
            for (i = 0; i < scores.length; i++) {
                p = scores[i];
                if (next.indexOf(p) < 0) tint("score" + pidOf(p), null, "washColor", "");
            }
            scores = next;
        }
        for (i = 0; i < scores.length; i++) {
            p = scores[i];
            var team = teamOf(p, 40);
            tint("score" + pidOf(p), p, "washColor", team === "team1" ? a : team === "team2" ? b : "");
        }
    }
    // Preserve the game's frame, clipping and level progress. The original
    // fill is mint (#78ffc9). Compensate for its RGB before multiplying by
    // washColor, using one brightness factor to keep all channels in range.
    function jarTint(hex) {
        var c = rgb(hex);
        c[0] *= 255 / 120;
        c[2] *= 255 / 201;
        var gain = Math.max(1, Math.max.apply(null, c) / 255);
        return ["#" + c.map(function (v) {
            return ("0" + Math.round(v / gain).toString(16)).slice(-2);
        }).join(""), gain.toFixed(4)];
    }
    function levelJar(hex) {
        if (!hex && !levelJar.hex) return;
        var parts = hex ? paintChildren("level", HUD_P, "SoulsLevelImages", 10000) : [];
        if (hex && !parts.length) {
            var frame = byId("SoulsFrame"), fillPanel = byId("SoulsFill");
            if (levelJar.frame !== frame || levelJar.fill !== fillPanel || !levelJar.fallback) {
                levelJar.frame = frame; levelJar.fill = fillPanel;
                levelJar.fallback = [frame, fillPanel];
            }
            parts = levelJar.fallback;
        }
        if (hex === levelJar.hex && parts === levelJar.parts) return;
        if (hex && hex !== levelJar.hex) levelJar.tint = jarTint(hex);
        var list = [];
        for (var i = 0; i < parts.length; i++) {
            var p = parts[i];
            if (!ok(p)) continue;
            if (p.id === "SoulsFrame") list.push([p, "washColor", hex, "none"]);
            if (p.id === "SoulsFill") {
                list.push([p, "washColor", levelJar.tint[0], "none"]);
                list.push([p, "brightness", levelJar.tint[1], "1"]);
                list.push([p, "opacity", "0.9", "0.4"]);
            }
        }
        styleList("vasuLevelJar", list);
        levelJar.hex = hex; levelJar.parts = parts;
    }
    function colours(s) {
        elementTints(s);
        levelJar(s.cLv);
        var topOn = s.cT1 || s.cT2 || s.cB1 || s.cB2 || s.cKs;
        if (topOn || cards.length) {
            var now = Date.now();
            if (s.cKs && streak.hex !== s.cKs)
                streak = { hex: s.cKs, f: flame(s.cKs), plate: lighter(s.cKs, 0.55), coin: lighter(s.cKs, 0.4) };
            if (topOn) cardList();
            for (var i = cards.length - 1; i >= 0; i--) {
                var e = cards[i];
                if (topOn && ok(e.card)) paintCard(e, s, now);
                else { paintCard(e, null, now); delete cardIndex[e.id]; cards.splice(i, 1); cardSource = null; }
            }
        }
        scoreColours(s.cT1, s.cT2);
        if (s.cSi || colours.si) tint("parry", s.cSi && byId("parry_unavailable"), "washColor", s.cSi);
        if (s.cRl || colours.rl) tint("reload", s.cRl && byId("attackDelayedReloading"), "washColor", s.cRl);
        if (s.cSi !== colours.si || s.cRl !== colours.rl) {
            colours.si = s.cSi; colours.rl = s.cRl;
            if (quick.on) quickColours(s);
        }
        if ((s.cSi || s.cRl) && !quick.on) { quick.on = true; quick(); }
    }
    function airTint(id, cls, hex) {
        var p = hex && byId(id), active = p && p.BHasClass("depleted");
        tint(cls, active && paintChildren(id, p, cls)[0], "washColor", active && hex);
    }
    function reloading(p) { return p.BHasClass("reloading"); }
    function quickColours(s) {
        if (s.cSi || quick.si) {
            airTint("air_jumps", "air_move_icon--jump", s.cSi);
            airTint("air_dashes", "air_move_icon--dash", s.cSi);
        }
        if (s.cRl || quick.rl) {
            var bar = s.cRl && byId("attack_delayed_progress_bar");
            tint("ring", bar, "borderColor", bar && upFind(bar, reloading, 6) && s.cRl);
        }
        quick.si = s.cSi; quick.rl = s.cRl;
    }
    // these show for a second or less, so they are followed ten times a second, and only while they have a colour
    function quick() {
        if (!running || !ok(HUD_P)) { quick.on = false; return; }
        var s = cfg.vasu;
        quickColours(s);
        if (s.cSi || s.cRl) $.Schedule(0.1, quick); else quick.on = false;
    }

    function top() { return R; }          // camera() below asks for it
    __VASU_CAMERA__
    function apply(periodic) {
        if (!IN_HUD || !valid(HUD_P)) return;
        var s = normal(cfg.vasu);
        function mark(k, on) { if (HUD_P.BHasClass(k) !== !!on) HUD_P.SetHasClass(k, !!on); }
        function scale(k, cls) {
            if (last[k] === s[k]) return;
            if (last[k] && last[k] !== 100) mark(cls + last[k], false);
            if (s[k] !== 100) mark(cls + s[k], true);
            last[k] = s[k];
        }
        if (last.camFov !== s.camFov || last.camZoom !== s.camZoom) {
            camera(HUD_P, s);
            last.camFov = s.camFov; last.camZoom = s.camZoom;
        }
        if (last.dmgMode !== s.dmgMode) {
            conCmd("citadel_damage_text_cumulative_mode " + (s.dmgMode === 2 ? 0 : 1));
            last.dmgMode = s.dmgMode;
        }
        // the game keeps its own time until the picture crosshair has been on once
        var dur = s.xh ? s.xDur : last.xDur === undefined ? undefined : 0.1;
        if (last.xDur !== dur) { conCmd("citadel_crosshair_hit_marker_duration " + dur); last.xDur = dur; }
        mark("HudppDmg", s.dmgMode !== 0); mark("HudppDmgHits", s.dmgMode === 0);
        mark("HudppDmgStill", s.dmgStill);
        scale("dmgSize", "HudppDS"); scale("ammoCur", "HudppAC"); scale("ammoMax", "HudppAM");
        mark("HudppMissing", s.missing); mark("HudppNames", s.names); mark("HudppBuysOn", s.buys);
        mark("HudppRings", s.rings); mark("HudppMapUlt", s.mmult); mark("HudppCleanMM", s.mmClean);
        for (var n = 0; n < 4; n++) mark("HudppRB" + n, s.mmBar === n);
        mark("HudppXh", s.xh); mark("HudppXFlash", s.xFlash); mark("HudppXNoLines", !s.xLines); mark("HudppXGlow", s.xGlow);
        if (!periodic) { delete paintNodes.hits; xhLive(s); colours(s); }
    }
    function reminders(due) {
        // HUD++ gives each clip a two-second window, even after a missed tick.
        for (var i = 0; i < sounds.length; i++) {
            var a = sounds[i], at = a[0];
            if (due < at || due >= at + 2 || sent[at] || !cfg.vasu["v" + at]) continue;
            sent[at] = true;
            var event = a[1] + "_Highest";
            try {
                if (typeof HUD_P.PlayPanelSound === "function") { HUD_P.PlayPanelSound(event); return; }
            } catch (e) { /* Some HUD panel types expose only the dispatch path. */ }
            $.DispatchEvent("PlaySoundEffect", event);
            return;
        }
    }
    __VASU_WIDGETS__
    function tick() {
        if (!IN_HUD || !valid(HUD_P)) return;
        st("VASU+ timers", timersTick);
        st("VASU+ widgets", vasuWidgets);      // on its own: a panel the game changed must not stop the crosshair and the colours
        xhLive(cfg.vasu); colours(cfg.vasu);
    }
    return { apply: apply, pages: pages, tick: tick, elementColours: elementColours };
})();
Object.keys(vasu.pages).forEach(function (k) { PAGES[k] = vasu.pages[k]; PREVIEW[k] = PREVIEW.hud; });
