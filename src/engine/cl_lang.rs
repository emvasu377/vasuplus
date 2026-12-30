//! The TSV addresses the original UTF-8 archive, before any other edits.
use super::{edit, R};

pub(super) fn build(src: &str, tsv: &str, ru: bool) -> R<String> {
    let mut out = String::with_capacity(src.len() + tsv.len());
    let mut at = 0;
    for line in tsv.lines() {
        let mut row = line.split('\t');
        let (Some(pos), Some(en), Some(tr), None) = (
            row.next().and_then(|p| p.parse::<usize>().ok()),
            row.next(), row.next(), row.next(),
        ) else {
            return Err(format!("CustomLock: строка перевода {line}"));
        };
        if pos < at || en.is_empty() || !src.get(pos..).is_some_and(|s| s.starts_with(en)) {
            return Err(format!("CustomLock: перевод не подходит к скрипту: {pos} {en}"));
        }
        out.push_str(&src[at..pos]);
        if en == tr {
            out.push_str(en); // e.g. the game's "Chat" panel
        } else {
            // Both strings and the three parser regexes are already JS literals.
            out.push_str("vLangText(");
            out.push_str(tr);
            out.push(',');
            out.push_str(en);
            out.push(')');
        }
        at = pos + en.len();
    }
    out.push_str(&src[at..]);
    let runtime = include_str!("cl_lang.js")
        .replace("__AUTO_RU__", &ru.to_string())
        .replace("__TAB_NAMES__", &serde_json::to_string(&super::PAGES).map_err(|e| e.to_string())?);
    let start = "function clMain(again) {";
    edit(&mut out, start, &format!("{start}\n{runtime}\n"))?;
    edit(&mut out, "bindGlobalKeys();", "vLangInit();\n    bindGlobalKeys();")?;
    edit(&mut out, "function refreshLooks(why) {", "function refreshLooks(why) { vLangSync();")?;
    edit(&mut out, "if (ch) refreshLooks(", "vLangLoaded(); if (ch) refreshLooks(")?;
    Ok(out)
}

// The window and extra pages are inserted after the archive edits.
pub(super) fn finish(src: &mut String) -> R<()> {
    let head = "function vtr(a, b) {";
    let start = src.find(head).ok_or("VASU+: нет vtr")? + head.len();
    let end = start + src[start..].find('}').ok_or("VASU+: конец vtr")?;
    src.replace_range(start..end, " return vRu() ? a : b; ");
    let start = src.find("var vasu = (function () {").ok_or("VASU+: нет страниц")?;
    let end = start + src[start..].find("Object.keys(vasu.pages)").ok_or("VASU+: конец страниц")?;
    let mut pages = src[start..end].to_string();
    for flag in ["true", "false"] {
        pages = pages.replace(&format!("var ru = {flag}, hasVoice ="), "var hasVoice =");
    }
    pages = pages.replace("ru ? ", "vRu() ? ");
    src.replace_range(start..end, &pages);
    Ok(())
}
