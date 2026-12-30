function tickUpgrades() {
    if (!inMatch) {
        if (upSlots.length) { upSlots = []; upSeen = []; upSlotsAt = 0; }
        pipOpen = false;
        return;
    }
    var abilities = partOn("abilities"), pips = partOn("pips"), now = Date.now();
    if (!abilities && !pips && !partOn("outline")) return;
    var dirty = false;
    if (!upSlotsAt || now - upSlotsAt >= 4000 || !upSlots.every(valid)) {
        upSlotsAt = now;
        var slots = [];
        for (var i = 1; i <= 4; i++) {
            var s = byId("slot_signature_" + i, 1000);
            if (valid(s)) slots.push(s);
        }
        dirty = slots.length !== upSlots.length;
        upSlots = slots;
    }
    for (var n = 0; n < upSlots.length; n++) {
        var slot = upSlots[n], tier = slotTier(slot), count = slot.GetChildCount();
        var prev = upSeen[n];
        if (!prev || prev.p !== slot || prev.tier !== tier || prev.count !== count) {
            upSeen[n] = { p: slot, tier: tier, count: count };
            dirty = true;
        }
    }
    upSeen.length = upSlots.length;
    if (dirty) {
        partCache.abilities = partCache.pips = partCache.badge = null;
        ringAt = 0;
    }
    // A hero switch can replace individual images without changing a tier.
    if (dirty || now >= ringAt) {
        ringAt = now + 1000;
        var c = partCache.abilities;
        if (c && !c.list.every(function (x) { return valid(x[0]); })) partCache.abilities = null;
        if (abilities) paintPart("abilities", true);
        dimRings(abilities);
    }
    var open = scoreboardOpen();
    if (open && !pipOpen) partCache.pips = null;
    if (pips && (open || dirty || pipOpen)) paintPart("pips", true);
    pipOpen = open;
}
