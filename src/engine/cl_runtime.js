// Keep the same cadence but separate independent bursts from the main HUD tick.
// Never queue a second copy or run deferred work on a discarded HUD.
function hudPhase(delay, label, fn) {
        if (!inMatch || editing || tick <= 8) { st(label, fn); return; }
        var frame = tick;
        $.Schedule(delay, function () {
            if (frame === tick && running && valid(ctx) && valid(layer)) st(label, fn);
        });
    }
    function loop() {
        if (!running || !valid(layer) || !valid(ctx)) { running = false; return; }
        tick++;
        try { layer.SetAttributeInt("cl_beat", nowS()); } catch (e) {}
        try {
            pfStart();
            var tabUp = scoreboardOpen(), shop = globalCls("gShopOpen");
            var esc = escOpen(), ui = editing || esc || winOpen();
            var early = tick <= 8, second = tick % 4;
            // Settings are read on entry, not polled in combat.
            if (esc && !escWas) st("open Esc", function () { loadCfg("Esc opened"); injectPlay(); });
            escWas = esc;
            if (early || (esc && !valid(escBtn))) st("esc button", injectEsc);
            if (esc && second === 1) st("settings strip", injectSettings);
            if (playPanel && !esc) st("play panel", closePlayPanel);
            if (early || ui && second === 1) st("startup", function () { keepItemTags(false); applyMySet(false); xhThemedBoot(); });
            if (ui && tick % 8 === 3) st("settings page", brIdle);
            if (tick % 8 === 5 && hideoutNow()) st("party lane", partyLaneTick);

            if (!ed.drag) st("widgets", function () {
                tickWidgets();
                if (editing || early || tick % 2) placeHosts();
            });
            if (gpLiftN) st("hud drag", gpLiftTick);
            if (editing || otB.raw) st("orange track", otPublish);
            if (!pgRolls()) hudPhase(0.055, "colours", themeSlice);
            if (musWant() || mus.page || mus.ui || ui && tab === "music") st("music", tickMusic);
            pfStep("widgets");

            st("map aim", tickMapAim);
            if (tabUp || tabm.was || early || ui || tick % 8 === 1) st("tab map", tickTabMap);
            if (tabBigF() > 1) st("tab minimap", tabBigStart);
            if (cfg.itemcd.on || ic.items.length || ic.mh) hudPhase(0.11, "item cooldowns", tickItemCd);
            if (hb.look !== "game" || hpLook() !== "game") st("health bar", tickHp);
            if (tick % 2 || editing || tabUp) hudPhase(0.165, "ult timers", tickUlt);
            st("extras", tickExtras);
            if (editing || early || tick % 2) st("built-in bits", tickHudBits);
            pfStep("live");

            if (tick % 2 === 0) {
                // One game clock. No upstream objective scheduler or second copy of the reminders.
                st("clock", function () { clockNow = parseClock(labelText(gameClock())); });
                var nowIn = clockNow !== null;
                if (nowIn && !inMatch) st("match start", function () {
                    loadCfg("match started");
                    if (gpSig) gpRefit("a match started");
                });
                inMatch = nowIn;
                hudPhase(0.165, "VASU+ widgets", vasu.tick);
                pfStep("map and voice");
            }
            if (second === 1) {
                st("top bar", readBars);
                st("dead state", function () {
                    var lb = localBar(), dp = byId("gameplay_hud_dead");
                    var dead = !!((dp && shown(dp)) || (lb && lb.respawn > 0));
                    if (dead !== deadNow) { deadNow = dead; applyFade(); }
                });
                if (leadOn() || lead.n) st("soul lead", tickOverlays);
                st("kill feed", tickFeed);
                st("hero profile", tickHero);
                st("own marker", tickMe);
                st("minimap icons", mmIcoClasses);
                if ((shop || tabUp) && store.loadedOnce && !cfg.compactStats && !cstat.on) st("stats sweep", csSweep);
                pfStep("top bar");
            }
            if (tick % 8 === 3) {
                if (!pgRolls()) st("looks", function () { applyAll(true); });
                st("boxes", gpRefitWatch);
                if (shop) st("shop pictures", preloadShop);
            }
        } catch (e) { logErr("tick error", e); }
        pfEnd("a tick");
        $.Schedule(0.25, loop);
    }
