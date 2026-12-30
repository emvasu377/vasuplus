//! CustomLock 1.52. Ручной перенос перезарядок из игрового ряда эффектов.
use super::{edit, R};

// При merge редактор двигает образец, а icDraw рисует в #StatusEffects.
// Отвязываем только при переносе. setGroupEntry вызывается и при смене
// размера, сбросе и применении пресета, поэтому перехватывать его нельзя.
const EDITS: &[(&str, &str)] = &[
    (r#"function icSE() {"#, r#"function icMove(ids) {
        if (ids.indexOf("itemcd") < 0) return;
        // A pending scaleWidgets recheck would move the row back to its old centre.
        if (swBase && swBase.k.split(",").indexOf("itemcd") >= 0) swBase = null;
        if (!cfg.itemcd.on || !cfg.itemcd.merge) return;
        cfg.itemcd.merge = false;
        icReset();
        icUnmerge();
        // Keep the host being dragged alive. The next tick fills its live slot.
        ic.wasMerged = false;
        return { icMerge: true };
    }
    function icSE() {"#),
    (r#"if (d.kind !== "panel" && !d.noUndo) pushUndo();"#,
     r#"if (d.kind !== "panel" && !d.noUndo) pushUndo(d.kind === "host" && icMove(d.hs.g.ids));"#),
    (r#"rr = unionRect(rest);
        pushUndo();"#,
     r#"rr = unionRect(rest);
        pushUndo(icMove([id]));"#),
    (r#"pushUndo();
                var sn = snapRect(r.x, r.y, hs.w, hs.h, snapTargets(hs.key));"#,
     r#"pushUndo(icMove(hs.g.ids));
                var sn = snapRect(r.x, r.y, hs.w, hs.h, snapTargets(hs.key));"#),
    (r#"if (t - ed.nudgeAt > 1500) pushUndo();"#,
     r#"var movedItems = hosts[k] && icMove(hosts[k].g.ids);
        if (movedItems || t - ed.nudgeAt > 1500) pushUndo(movedItems);"#),
    (r#"var x = L.x || {}; cfg.layout = L.l;"#,
     r#"var x = L.x || {}; cfg.layout = L.l;
        if (x.icMerge) cfg.itemcd.merge = true;"#),
];

pub(super) fn patch(src: &mut String) -> R<()> {
    for &(from, to) in EDITS {
        edit(src, from, to)?;
    }
    Ok(())
}
