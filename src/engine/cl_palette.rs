//! Replace the broad periodic colour pass with state checks. A source change
//! must match all anchors, otherwise fail the staged build before installation.
use super::{edit, swap, R};
const PALETTE: &str = include_str!("cl_palette.js");

pub(super) fn patch(s: &mut String) -> R<()> {
    swap(s, "function paintPart(key, on) {", "// ---------- Bake at launch", PALETTE)?;
    swap(s, "// r118: the every-2-s", "// what CustomLock found and set", "")?;
    // Tabs and upgrades have one owner. Check for new panels and state changes
    // instead of scheduling three full passes per upgrade.
    swap(s, "var upSlots = [], upSlotsAt = 0,", "var TIER_CLS =",
         "var upSlots = [], upSlotsAt = 0, upSeen = [], pipOpen = false, ringAt = 0;\n    ")?;
    swap(s, "function tickUpgrades() {", "function upLoop() {", include_str!("cl_upgrade.js"))?;
    // Only the active owner for the reticle may write styles. The game's
    // crosshair must also recover after switching back from the picture one.
    edit(s, r#"if (gid === "hitmarker" && cfg.vasu.hitTint) return false;"#,
         r#"if (gid === "hitmarker" && (cfg.vasu.hitTint || cfg.vasu.xh)) return false;"#)?;
    edit(s, "return [palGen, T.accent, cfg.hudStyle,",
         r#"return [palGen, gid === "hitmarker" && (cfg.vasu.hitTint || cfg.vasu.xh), T.accent, cfg.hudStyle,"#)?;
    // The HUD++ names, buys and tints read the same top-bar list synchronously.
    // Recheck on the next tick and when another consumer has replaced the list.
    edit(s, "function ultFind() {", r#"function ultFind() {
        if (ult.checked === tick && ult.source === ult.list) return ult.list;
        ult.source = scanUltCards();
        ult.checked = tick;
        return ult.source;
    }
    function scanUltCards() {"#)?;
    // A periodic pass handles panel replacement. No need to repeat the
    // positioning pass that just ran in the widgets phase on this same tick.
    edit(s, "applyTheme(periodic); applyFade(); if (IN_HUD) placeHosts();",
         "applyTheme(periodic); applyFade(); if (!periodic && IN_HUD) placeHosts();")?;
    Ok(())
}
