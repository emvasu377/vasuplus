//! Deadlock PLUS 1.03a. Reuse match state and limit profile work to visible panels.
type Edits = &'static [(&'static str, &'static str)];

// The heartbeat counts Esc as in-game, while the HUD hides for Esc as well.
// A second reason to hide (e.g. spectator mode) must still win over Esc.
const MATCH: Edits = &[
    (r#"function inGame() {
        away();
        for (var m = 0; m < up.length; m++) for (var n = 0; n < AWAY.length; n++) if (AWAY[n] !== "ShowEscapeMenu" && up[m].BHasClass(AWAY[n])) return false;
        return up.length > 0;"#,
     r#"function inGame(flags) {
        var other = away(flags);
        flags.hidden = other || !!flags.esc;
        return up.length > 0 && !other;"#),
    (r#"function away() {"#, r#"function away(flags) {"#),
    (r#"if (up[m].BHasClass(AWAY[n])) return true;"#,
     r#"if (up[m].BHasClass(AWAY[n])) {
            if (!flags || AWAY[n] !== "ShowEscapeMenu") return true;
            flags.esc = true;
        }"#),
    (r#"try { if (inGame()) { var top = hud;"#,
     r#"var flags = {}, wasEditing = edit && edit.open;
        try { if (inGame(flags)) { var top = hud;"#),
    (r#"if (away()) { idle = true; return false; }"#,
     r#"if (wasEditing || flags.hidden === undefined ? away() : flags.hidden) { idle = true; return false; }"#),
    // This build's shopTick always returns immediately after blankShop().
    (r#"shopTick(root, !away());"#, r#"shopTick(root, false);"#),
];

// Keep raw labels in the stability key and numeric games in the site signature.
// No cached player, hero or stat survives a callback or an asynchronous update.
const PROFILE: Edits = &[
    // A mounted profile can stay hidden for the entire match. Allow the
    // legacy PageVisible fallback only after the panel has actually laid out.
    (r#"return v || !everVisible;"#,
     r#"return root.visible !== false && (v || (!everVisible && root.actuallayoutwidth > 0 && root.actuallayoutheight > 0));"#),
    (r#"try { rankedIds(root); } catch (e7) {}"#,
     r#"if (onScreen(root)) try { rankedIds(root); } catch (e7) {}"#),
    (r#"if (pickHeroes(root)) { $.Schedule(0.0, fast); return; }
            var nowF = Date.now();
            if (nowF - fastAt < 14) { $.Schedule(0.0, fast); return; }
            fastAt = nowF;"#,
     r#"var nowF = Date.now();
            if (nowF - fastAt < 14) { $.Schedule(0.0, fast); return; }
            fastAt = nowF;
            if (pickHeroes(root)) { $.Schedule(0.0, fast); return; }"#),
    (r#"function calm(root, section) {
        var key = [friendCode(root), section, labelIn(find(root, "GamesPlayedContainer")), labelIn(find(root, "GamesWonContainer")), pageStats(root).join()].join("|");"#,
     r#"function calm(root, section, acc, played, won, stats) {
        var key = [acc, section, played, won, stats.join()].join("|");"#),
    (r#"var games = num(labelIn(find(root, "GamesPlayedContainer"))), sig = [games, labelIn(find(root, "GamesWonContainer")), pageStats(root).join()].join("|");"#,
     r#"var played = labelIn(find(root, "GamesPlayedContainer")), games = num(played), won = labelIn(find(root, "GamesWonContainer")), stats = pageStats(root);
        var sig = [games, won, stats.join()].join("|");"#),
    (r#"calm(root, sectionName(root))"#, r#"calm(root, sectionName(root), acc, played, won, stats)"#),
    (r#"var own = num(labelIn(find(root, "GamesPlayedContainer"))), wins = num(labelIn(find(root, "GamesWonContainer")));"#,
     r#"var played = labelIn(find(root, "GamesPlayedContainer")), own = num(played), won = labelIn(find(root, "GamesWonContainer")), wins = num(won);"#),
    (r#"if (oid && own > 0 && wins >= 0 && wins <= own && calm(root, name)) { var ofAcc = friendCode(root); (nativeOf[ofAcc] || (nativeOf[ofAcc] = {}))[oid] = [own, wins, pageStats(root), name]; }"#,
     r#"if (oid && own > 0 && wins >= 0 && wins <= own) {
                var ofAcc = friendCode(root), stats = pageStats(root);
                if (calm(root, name, ofAcc, played, won, stats)) (nativeOf[ofAcc] || (nativeOf[ofAcc] = {}))[oid] = [own, wins, stats, name];
            }"#),
    (r#"var here = num(labelIn(find(root, "GamesPlayedContainer"))) > 0 &&"#,
     r#"var played = num(labelIn(find(root, "GamesPlayedContainer"))), here = played > 0 &&"#),
    (r#"var n = num(labelIn(find(root, "GamesPlayedContainer"))), w2 ="#, r#"var n = played, w2 ="#),
    (r#"var games = num(labelIn(find(root, "GamesPlayedContainer"))), sig = [acc, games,"#,
     r#"var games = played, sig = [acc, games,"#),
    (r#"var fc = friendCode(root); if (fc && onScreen(root) && !pick.busy)"#,
     r#"var fc = onScreen(root) && !pick.busy && friendCode(root); if (fc)"#),
];

// Consecutive columns of one row use the same existing FIFO entry. Preserve
// the 40-row bound, IsValid check, miss handling and original eviction order.
const HISTORY: Edits = &[
    (r#"var rowsKept = [];"#, r#"var rowsKept = [], lastKeptRow = null;"#),
    (r#"var k = null;
        for (var i = 0; i < rowsKept.length; i++)"#,
     r#"var k = lastKeptRow && lastKeptRow.p === root ? lastKeptRow : null;
        for (var i = 0; !k && i < rowsKept.length; i++)"#),
    (r#"if (alive(k.l[cls])) return k.l[cls];"#,
     r#"lastKeptRow = k;
        if (alive(k.l[cls])) return k.l[cls];"#),
];

// CRC32 of the original DATA block, not the VPK. Reject changed control flow
// even if the local replacement strings happen to survive an upstream update.
const SCRIPTS: &[(&str, u32, Edits)] = &[
    ("panorama/scripts/dp_match.vjs_c", 0xac968456, MATCH),
    ("panorama/scripts/dp_profile.vjs_c", 0x44dcdc73, PROFILE),
    ("panorama/scripts/dp_history.vjs_c", 0x44c9e3dd, HISTORY),
];

// vres::edit_data assumes all resource blocks are in bounds. Check the table
// before passing it a third-party file, including blocks other than DATA.
fn data_crc(bytes: &[u8]) -> Option<u32> {
    let word = |p: usize| Some(u32::from_le_bytes(bytes.get(p..p + 4)?.try_into().ok()?) as usize);
    let table = 8 + word(8)?;
    if table < 16 || word(0)? != bytes.len() { return None; }
    let mut crc = None;
    for i in 0..word(12)? {
        let p = table + 12 * i;
        let start = p + 4 + word(p + 4)?;
        let block = bytes.get(start..start + word(p + 8)?)?;
        if &bytes[p..p + 4] == b"DATA" {
            if crc.is_some() { return None; }
            crc = Some(crc32fast::hash(block));
        }
    }
    crc
}

pub(super) fn patch(files: &mut crate::vpk::Files) -> super::R<bool> {
    let mut changed = false;
    for &(path, crc, edits) in SCRIPTS {
        let Some(data) = files.get_mut(path) else { continue };
        if data_crc(data) != Some(crc) { continue; }
        let mut applied = false;
        let next = crate::vres::edit_data(data, |mut js| {
            if edits.iter().any(|&(from, _)| js.matches(from).count() != 1) {
                return Ok(js);
            }
            for &(from, to) in edits {
                js = js.replacen(from, to, 1);
            }
            applied = true;
            Ok(js)
        })?;
        if applied {
            *data = next;
            changed = true;
        }
    }
    Ok(changed)
}
