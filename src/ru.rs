//! Русский язык для модов без перевода: при установке в скрипты мода добавляется словарь,
//! который переводит надписи на экране, и кнопка RU/EN в окнах настроек и сборок.
use crate::{vpk, vres};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Перевод модов, сделанный вручную (Settings Plus, Build Gem, Sound Mixer); новый мод добавляется сюда.
/// строки с «~» заменяются внутри фраз.
const KNOWN: &str = include_str!("ru_mods.tsv");

fn known() -> (BTreeMap<String, String>, Vec<(String, String)>) {
    let (mut full, mut parts) = (BTreeMap::new(), vec![]);
    for (en, ru) in KNOWN.lines().filter_map(|l| l.split_once('\t')) {
        match en.strip_prefix('~') {
            // пробел в конце перевода повторяет оригинал, даже если редактор его срезал
            Some(en) => parts.push((en.to_string(), if en.ends_with(' ') { format!("{} ", ru.trim_end()) } else { ru.to_string() })),
            None => { full.insert(en.to_string(), ru.replace("\\n", "\n")); }
        }
    }
    parts.sort_by_key(|p| std::cmp::Reverse(p.0.len()));
    (full, parts)
}

fn is_text(k: &str) -> bool {
    k.starts_with("panorama/") && (k.ends_with(".vjs_c") || k.ends_with(".vts_c") || k.ends_with(".vxml_c"))
}

fn is_script(k: &str) -> bool {
    k.starts_with("panorama/scripts/") && (k.ends_with(".vjs_c") || k.ends_with(".vts_c")) && !k.ends_with("_data.vjs_c")
}

/// Один блок LZ4 до конца входа или до первой неверной ссылки.
/// Блок LZ4 из одних литералов: сжатия нет, но игра читает его как обычный сжатый.
pub fn lz4_store(src: &[u8]) -> Vec<u8> {
    let mut out = vec![(src.len().min(15) as u8) << 4];
    if let Some(mut n) = src.len().checked_sub(15) {
        while n >= 255 {
            out.push(255);
            n -= 255;
        }
        out.push(n as u8);
    }
    out.extend_from_slice(src);
    out
}

pub fn lz4(src: &[u8]) -> Vec<u8> {
    let (mut out, mut p) = (Vec::new(), 0);
    let len = |p: &mut usize, mut n: usize| -> Option<usize> {
        if n == 15 {
            loop {
                let c = *src.get(*p)?;
                *p += 1;
                n += c as usize;
                if c != 255 { break; }
            }
        }
        Some(n)
    };
    let mut step = || -> Option<()> {
        let token = *src.get(p)?;
        p += 1;
        let n = len(&mut p, (token >> 4) as usize)?;
        out.extend_from_slice(src.get(p..p + n)?);
        p += n;
        let d = u16::from_le_bytes([*src.get(p)?, *src.get(p + 1)?]) as usize;
        p += 2;
        let m = len(&mut p, (token & 15) as usize)? + 4;
        if d == 0 || d > out.len() || out.len() > 8 << 20 {
            return None;
        }
        for _ in 0..m {
            out.push(out[out.len() - d]);
        }
        Some(())
    };
    while step().is_some() {}
    out
}

/// Строки разметки (блок LaCo, KV3 v5 со сжатием LZ4).
fn layout_strings(data: &[u8]) -> Vec<String> {
    let Some((_, b)) = vres::blocks(data).into_iter().find(|(k, _)| k == "LaCo") else { return vec![] };
    if b.len() < 120 || b[0] != 5 || b[20..24] != [1, 0, 0, 0] {
        return vec![];
    }
    lz4(&b[120..]).split(|&c| c == 0).filter_map(|s| String::from_utf8(s.to_vec()).ok()).collect()
}

/// Надпись, а не имя панели, класс или кусок кода.
fn looks_like_text(s: &str) -> bool {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[{}=;<>_\\\[\]|#$]|://|[a-z][A-Z]").unwrap());
    (3..=200).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_uppercase())
        && s.chars().any(|c| c.is_ascii_lowercase())
        && !s.contains(['\n', '\r', '\t'])
        && !CODE.is_match(s)
}

fn script_text(data: &[u8]) -> String {
    vres::blocks(data).into_iter().find(|(k, _)| k == "DATA").map(|(_, d)| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default()
}

fn literals(data: &[u8]) -> Vec<String> {
    static LIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""((?:[^"\\\n]|\\.){3,200})""#).unwrap());
    LIT.captures_iter(&script_text(data)).map(|c| c[1].to_string()).filter(|s| looks_like_text(s)).collect()
}

fn strings(files: &vpk::Files) -> Vec<String> {
    let mut out = std::collections::BTreeSet::new();
    for (k, d) in files.iter().filter(|(k, _)| is_text(k)) {
        if k.ends_with(".vxml_c") {
            out.extend(layout_strings(d).into_iter().filter(|s| looks_like_text(s)));
        } else {
            out.extend(literals(d));
        }
    }
    out.into_iter().collect()
}

/// Всплывающие подсказки записаны в разметке: id панели, следом `UIShowTextTooltipStyled( 'текст', стиль )`.
/// Возвращает id → (оригинал, перевод, стиль) для тех, что есть в словаре.
fn tips(strings: &[String], full: &BTreeMap<String, String>) -> BTreeMap<String, [String; 3]> {
    static TIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*UIShowTextTooltipStyled\(\s*'(.*)'\s*,\s*(\w+)\s*\)").unwrap());
    strings.windows(2).filter_map(|w| {
        let c = TIP.captures(&w[1])?;
        let en = c[1].replace("\\'", "'");
        let ru = full.get(&en)?.clone();
        Some((w[0].clone(), [en, ru, c[2].to_string()]))
    }).collect()
}

fn has_russian(files: &vpk::Files) -> bool {
    files.iter().filter(|(k, _)| is_text(k)).any(|(k, d)| {
        let text = if k.ends_with(".vxml_c") { layout_strings(d).concat() } else { script_text(d) };
        text.chars().filter(|c| ('а'..='я').contains(c)).count() > 20
    })
}

const JS_LANG: &str = r##"
function VasuLang(root) {
  while (root.GetParent()) root = root.GetParent();
  return root.GetAttributeString("vasuLang", "ru");
}
"##;
const JS_TR: &str = r##"function VasuTR(t) {
  var D = VasuDict;
  if (!t || VasuLang($.GetContextPanel()) !== "ru") return t;
"##;
const JS_DICT: &str = r##"  if (Object.prototype.hasOwnProperty.call(D.full, t)) return D.full[t];
  var out = t;
  D.parts.forEach(function (p) { if (out.indexOf(p[0]) >= 0) out = out.split(p[0]).join(p[1]); });
  return out;
}
(function () {
  var ctx = $.GetContextPanel(), delay = 0.5, button = null, label = null;
  // несколько скриптов одной панели делят её: обходить надписи достаточно одному
  if (ctx.Data().vasuWalk) return;
  ctx.Data().vasuWalk = true;
  var menu = /popup|settings|build|escape/i.test(ctx.paneltype + " " + ctx.id) || ctx.BHasClass("PopupSettings");
"##;
const JS_LABELS: &str = r##"  function walk(p, hit) {
    if (p.paneltype === "Label" && p !== label) {
      var d = p.Data(), t = p.text;
      if (VasuLang(ctx) !== "ru") {
        if (d.vasuRu !== undefined) { if (t === d.vasuRu) p.text = d.vasuEn; delete d.vasuRu; hit.n++; }
        else if (t && Object.prototype.hasOwnProperty.call(VasuDict.full, t)) hit.n++;
      } else if (d.vasuRu === t) hit.n++;
      else {
        var r = VasuTR(t);
        if (r !== t) { d.vasuEn = t; d.vasuRu = r; p.text = r; hit.n++; }
      }
    }
"##;
const JS_CONTROLS: &str = r##"    // подсказка из разметки: подменяем обработчик наведения, уход курсора остаётся как был
    var tip = p.id && Object.prototype.hasOwnProperty.call(VasuDict.tips, p.id) && VasuDict.tips[p.id];
    if (tip && !p.Data().vasuTip) {
      p.Data().vasuTip = true;
      p.SetPanelEvent("onmouseover", function () {
        $.DispatchEvent("UIShowTextTooltipStyled", p, tip[VasuLang(ctx) === "ru" ? 1 : 0], tip[2]);
      });
    }
    var kids = p.Children();
    for (var i = 0; i < kids.length; i++) walk(kids[i], hit);
  }
  function toggle() {
    var root = ctx;
    while (root.GetParent()) root = root.GetParent();
    root.SetAttributeString("vasuLang", VasuLang(ctx) === "ru" ? "en" : "ru");
    tick(true);
  }
  function show() {
    if (!button || !button.IsValid()) {
      button = ctx.FindChild("VasuLangButton");
      if (!button) {
        button = $.CreatePanel("Button", ctx, "VasuLangButton");
        var s = button.style;
        // слева сверху, под логотипом; шрифт и цвет как у заголовков игры
        s.horizontalAlign = "left"; s.verticalAlign = "top"; s.marginTop = "110px"; s.marginLeft = "40px";
        s.padding = "4px 14px"; s.backgroundColor = "#00000099"; s.border = "1px solid #FFEFD744"; s.borderRadius = "3px"; s.zIndex = "1000";
        label = $.CreatePanel("Label", button, "");
        label.style.fontFamily = "block"; label.style.color = "#FFEFD7"; label.style.fontSize = "20px"; label.style.letterSpacing = "2px";
        button.SetPanelEvent("onactivate", toggle);
      }
      label = button.GetChild(0);
    }
"##;
const JS_TICK: &str = r##"    label.text = VasuLang(ctx) === "ru" ? "RU / en" : "ru / EN";
  }
  function tick(once) {
    if (!ctx.IsValid()) return;
    var hit = { n: 0 };
    walk(ctx, hit);
    if (hit.n && menu) show();
    delay = hit.n ? 0.5 : Math.min(delay * 2, 5);
    if (once !== true) $.Schedule(delay, tick);
  }
  $.Schedule(0.1, tick);
})();
"##;

const BUILD_GEM: &str = "panorama/scripts/build_gem/build_gem.vjs_c";

// У Better Builds один таймер на окно. На штатных вкладках тоже нужны метки
// авторов и избранное. Читаем реальные поля и при том же числе строк:
// игра подставляет другие сборки в уже существующие панели.
const BB_SCAN: &str = r##"var ticks = 0, vasuDirty = true, vasuCount = -1, vasuTab, vasuReg;
    var vasuData = $.GetContextPanel().Data();
    function vasuHidden() {
        if (popup.BHasClass("Hidden") || popup.visible === false) return true;
        for (var p = popup.GetParent(); p; p = p.GetParent()) {
            if (p.visible === false) return true;
        }
        return popup.actuallayoutwidth === 0 || popup.actuallayoutheight === 0;
    }
    function vasuScanDue() {
        if (selector.BHasClass("BuildsLoading")) { ticks = 0; vasuCount = -1; return false; }
        var count = nativeList.GetChildCount(), tab = active ? 0 : selector.BHasClass("ShowMyBuilds") ? 1 : 2;
        if (count !== vasuCount || tab !== vasuTab || reg.state !== vasuReg) {
            vasuCount = count; vasuTab = tab; vasuReg = reg.state;
            ticks = 0; vasuDirty = true;
        }
        if (ticks > 0) { ticks--; return false; }
        // Оставляем исходную частоту до определения героя и при поиске.
        var detecting = !hero && reg.state === "ready" && heroTried < HERO_ATTEMPTS;
        ticks = SCAN_EVERY_TICKS * (detecting || searching ? 1 : 3) - 1;
        return true;
    }"##;

const BB_IDLE: &str = r##"if (!valid(popup) || !valid(host) || !valid(gemTab)) { alive = false; return; }
        try {
            if (vasuHidden()) {
                ticks = 0; vasuDirty = true;
                $.Schedule(0.5, tick);
                return;
            }"##;

const BB_STEP: &str = r##"$.Schedule(TICK_SECONDS, tick);
        try {
            if (vasuData.vasuBuildWalk) vasuData.vasuBuildWalk(vasuDirty);
            vasuDirty = false;
        } catch (e) { log("translation: " + e); }"##;

// Подсказки по-прежнему читают язык при наведении. При обходе он уже известен.
const BB_TR: &str = r##"function VasuTR(t, lookupOnly) {
  var D = VasuDict;
  if (!t || (!lookupOnly && VasuLang($.GetContextPanel()) !== "ru")) return t;
"##;
const BB_LABELS: &str = r##"  var ru, remaining = 0;
  function walk(p, hit) {
    if (p.paneltype === "Label" && p !== label) {
      var d = p.Data(), t = p.text;
      if (d.vasuText !== t || d.vasuRussian !== ru) {
        // Восстанавливать английский можно лишь пока виден наш перевод.
        var en = d.vasuRu !== undefined && t === d.vasuRu ? d.vasuEn : t;
        var translated = VasuTR(en, true);
        var next = ru ? translated : en;
        d.vasuEn = en;
        d.vasuRu = translated !== en ? translated : undefined;
        if (next !== t) p.text = next;
        d.vasuText = next;
        d.vasuRussian = ru;
        hit.changed = true;
      }
      if (d.vasuRu !== undefined) hit.n++;
    }
"##;
const BB_TICK: &str = r##"    var text = ru ? "RU / en" : "ru / EN";
    if (label.text !== text) label.text = text;
  }
  function tick(force) {
    if (!force && remaining-- > 0) return;
    ru = VasuLang(ctx) === "ru";
    var hit = { n: 0, changed: false };
    walk(ctx, hit);
    if (menu && (hit.n || button)) show();
    // В тиках Better Builds (0,2 с). Наличие перевода не означает изменение.
    delay = force || hit.changed ? 2 : Math.min(delay * 2, 8);
    remaining = delay - 1;
  }
  ctx.Data().vasuBuildWalk = tick;
})();
"##;

fn translated_script(path: &str, src: &str, dict: &str) -> String {
    // Меняем только известную версию цикла. При несовпадении оставляем
    // исходный скрипт с автономным переводчиком, без частичного патча.
    let patches = [
        ("var ticks = 0;", BB_SCAN),
        ("function render() {", "function render() {\n        vasuDirty = true;"),
        ("if (!valid(popup) || !valid(host) || !valid(gemTab)) { alive = false; return; }\n        try {", BB_IDLE),
        (r#"ticks++ % SCAN_EVERY_TICKS === 0 && !selector.BHasClass("BuildsLoading")"#, "vasuScanDue()"),
        ("$.Schedule(TICK_SECONDS, tick);", BB_STEP),
    ];
    if path == BUILD_GEM {
        let mut gem = src.replace("\r\n", "\n");
        if patches.iter().all(|(from, _)| gem.matches(*from).count() == 1) {
            for (from, to) in patches {
                gem = gem.replacen(from, to, 1);
            }
            return [gem.as_str(), ";", dict, JS_LANG, BB_TR, JS_DICT, BB_LABELS, JS_CONTROLS, BB_TICK].concat();
        }
    }
    [src, ";", dict, JS_LANG, JS_TR, JS_DICT, JS_LABELS, JS_CONTROLS, JS_TICK].concat()
}

/// Добавляет перевод в файлы мода. Моды без скриптов, со своим русским и те, чьих строк нет в словаре, не меняются.
pub fn translate(files: &mut vpk::Files) -> Result<(), String> {
    if !files.keys().any(|k| is_script(k)) || has_russian(files) {
        return Ok(());
    }
    let (full, parts) = known();
    let found = strings(files);
    // пара общих слов («All», «Hero») не повод вставлять перевод в чужой мод
    let hits = found.iter().filter(|s| full.contains_key(*s)).count();
    if hits < 10 || hits * 5 < found.len() {
        return Ok(());
    }
    static TIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"("UIShowTextTooltip",\s*[\w.]+,\s*)([\w.]+)\)"#).unwrap());
    // что подключено к полоскам здоровья, не трогаем
    let per_unit: Vec<String> = files.iter().filter(|(k, _)| k.contains("unit_status") && k.ends_with(".vxml_c")).flat_map(|(_, d)| layout_strings(d)).collect();
    // только скрипты, которые сами пишут надписи: остальные грузятся на каждой полоске здоровья, лишняя работа там стоит FPS
    let ui: Vec<String> = files.iter().filter(|(k, d)| is_script(k) && !per_unit.iter().any(|s| s.ends_with(k.as_str())) && literals(d).iter().filter(|s| full.contains_key(*s)).count() >= 10).map(|(k, _)| k.clone()).collect();
    let layouts: Vec<String> = files.iter().filter(|(k, _)| k.ends_with(".vxml_c")).flat_map(|(_, d)| layout_strings(d)).collect();
    let tips = tips(&layouts, &full);
    let dict = format!("\nvar VasuDict = {};\n", serde_json::json!({"full": full, "parts": parts, "tips": tips}));
    for k in ui {
        let d = vres::edit_data(&files[&k], |s| Ok(translated_script(&k, &TIP.replace_all(&s, "${1}VasuTR(${2}))"), &dict)))?;
        files.insert(k, d);
    }
    Ok(())
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn build_gem_only_and_all_or_nothing() {
        let src = r#"var ticks = 0;
    function render() {}
    function tick() {
        if (!valid(popup) || !valid(host) || !valid(gemTab)) { alive = false; return; }
        try {
            if (ticks++ % SCAN_EVERY_TICKS === 0 && !selector.BHasClass("BuildsLoading")) {}
        } catch (e) {}
        $.Schedule(TICK_SECONDS, tick);
    }"#;
        let original = translated_script("panorama/scripts/other.vjs_c", src, "");
        assert!(original.starts_with(src) && original.contains("$.Schedule(0.1, tick)"));
        let gem = translated_script(BUILD_GEM, &src.replace('\n', "\r\n"), "");
        assert!(gem.contains("if (vasuHidden())") && gem.contains("vasuBuildWalk = tick"));
        assert!(!gem.contains("$.Schedule(0.1, tick)"));
        for changed in [src.replace("function render()", "function draw()"), src.repeat(2)] {
            assert_eq!(translated_script(BUILD_GEM, &changed, ""), translated_script("other", &changed, ""));
        }
    }

    #[test]
    fn text_and_lz4() {
        assert!(looks_like_text("Shadow depth bias") && looks_like_text("High"));
        assert!(!looks_like_text("HeroBuildList") && !looks_like_text("#token") && !looks_like_text("a b"));
        // 3 литерала «abc», затем повтор 6 байт на 3 назад
        assert_eq!(lz4(&[0x32, b'a', b'b', b'c', 3, 0]), b"abcabcabc");
        for n in [0, 14, 15, 269, 270, 70_000] {
            let data: Vec<u8> = (0..n).map(|i| i as u8).collect();
            assert_eq!(lz4(&lz4_store(&data)), data, "{n}");
        }
        assert!(known().0.contains_key("Video Presets") && !known().1.is_empty());
        let layout = ["Row".to_string(), "UIShowTextTooltipStyled( 'Blood on hits.', SettingsMenuTooltip )".to_string()];
        let t = tips(&layout, &known().0);
        assert!(t["Row"][1].contains('\n') && t["Row"][2] == "SettingsMenuTooltip");
    }
    /// на настоящем моде: VASU_TEST_MOD=pak.vpk VASU_TEST_OUT=out.vpk cargo test -- --ignored mod_ru
    #[test]
    #[ignore]
    fn mod_ru() {
        let mut files = vpk::read(&std::env::var("VASU_TEST_MOD").unwrap()).unwrap();
        let before = files.clone();
        let out = std::env::var("VASU_TEST_OUT").unwrap();
        translate(&mut files).unwrap();
        if std::env::var("VASU_DUMP").is_ok() { for k in before.keys().filter(|k| is_text(k)) { println!("FILE {k}"); } println!("RUS {}", has_russian(&before)); for s in strings(&before) { println!("STR {s}"); } }
        println!("tips {}", tips(&before.iter().filter(|(k, _)| k.ends_with(".vxml_c")).flat_map(|(_, d)| layout_strings(d)).collect::<Vec<_>>(), &known().0).len());
        println!("strings {} changed {}", strings(&before).len(), files.iter().filter(|(k, v)| before[*k] != **v).count());
        vpk::write(&out, &files).unwrap();
    }
}
