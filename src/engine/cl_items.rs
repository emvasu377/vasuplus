//! Apply after cl_light. Keep the upstream cooldown clock, editor and merge lifecycle.
use super::{edit, swap, R};

const ITEMS: &str = include_str!("cl_items.js");

pub(super) fn patch(s: &mut String) -> R<()> {
    // Reuse cl_perf's validated, expiring label cache for the charge counter too.
    edit(
        s,
        "var panel = byClass(p, key, 6)[0];",
        r#"var panel;
        if (key === "charges") {
            try { panel = p.FindChildTraverse("charges"); } catch (e) { }
            if (!panel) panel = findIn(p, hasId("charges"), 8)[0];
        } else panel = byClass(p, key, 6)[0];"#,
    )?;
    // Localised names often take the CSS fallback. Only cache positive matches.
    edit(
        s,
        "var cs = Object.keys(t.pc);",
        r#"if (p._vasuPassive && p.BHasClass(p._vasuPassive)) return true;
        var cs = t.pcKeys || (t.pcKeys = Object.keys(t.pc));"#,
    )?;
    edit(
        s,
        "if (p.BHasClass(cs[i])) return true;",
        "if (p.BHasClass(cs[i])) { p._vasuPassive = cs[i]; return true; }",
    )?;
    edit(
        s,
        "var cs = Object.keys(t.c);",
        "var cs = t.iconKeys || (t.iconKeys = Object.keys(t.c));",
    )?;
    edit(
        s,
        "function icHidden(n) { return (cfg.itemcd.hide || []).indexOf(icKey(n))",
        "function icHidden(n, key) { return (cfg.itemcd.hide || []).indexOf(key || icKey(n))",
    )?;
    edit(
        s,
        "function icCharges(p, name) {",
        "function icCharges(p, name, key) {",
    )?;
    edit(s, "IC_CHG[icKey(name)]", "IC_CHG[key || icKey(name)]")?;

    // Remove the old renderer before inserting its replacement with icRead.
    swap(s, "function icShown() {", "function tickItemCd() {", "")?;
    swap(s, "function icDraw() {", "function icAnim() {", "")?;
    swap(s, "function icRead() {", "// r100 (the user:", ITEMS)?;
    edit(s, "function icCharge(x) {", "function icCharge(x, now) {")?;
    edit(
        s,
        "(Date.now() - c.chAt)",
        "((now === undefined ? Date.now() : now) - c.chAt)",
    )?;
    edit(
        s,
        "var l = icRead(), t = Date.now();",
        "var l = icRead(), t = Date.now(), first = null;",
    )?;
    edit(
        s,
        "if (x.cool) {\n                // the label steps",
        "if (x.cool) {\n                if (!first) first = x;\n                // the label steps",
    )?;
    swap(
        s,
        "if (!ic.said && l.some(",
        r#"log("item cooldowns: " +"#,
        "if (!ic.said && first) { ic.said = true; var f = first; ",
    )?;

    // Cache writes on our private tiles. Editor samples pass a fixed charge (x.chs).
    edit(
        s,
        "function icPaint(u, x, left, tot)",
        "function icPaint(u, x, left, tot, charge)",
    )?;
    edit(s, "x.chs : icCharge(x)", "x.chs : charge")?;
    edit(
        s,
        "if (u.pct.text !== pc) u.pct.text = pc;",
        "if (u.pc !== pc) u.pct.text = u.pc = pc;",
    )?;
    edit(
        s,
        "if (u.lab.text !== s) u.lab.text = s;",
        "if (u.s !== s) u.lab.text = u.s = s;",
    )?;
    edit(
        s,
        "if (u.chl.text !== c) u.chl.text = c;",
        "if ((u.count || \"\") !== c) u.chl.text = u.count = c;",
    )
}
