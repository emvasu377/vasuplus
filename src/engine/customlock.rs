//! Local composition of the unmodified CustomLock 1.52 archive (0ranges_)
//! and selected HUD++ widgets (Jcstani). Never modify either cached source.
use super::*;

#[path = "cl_move.rs"]
mod cl_move;
#[path = "cl_perf.rs"]
mod cl_perf;
#[path = "cl_light.rs"]
mod cl_light;
#[path = "cl_palette.rs"]
mod cl_palette;
#[path = "cl_items.rs"]
mod cl_items;
#[path = "cl_discovery.rs"]
mod cl_discovery;
#[path = "cl_lang.rs"]
mod cl_lang;

const ARCHIVE: &str = "customlock_v152_huddrag.zip";
const DOWNLOAD: &str = "https://gamebanana.com/dl/1957490";
const SCRIPT: &str = "panorama/scripts/customlock.vts_c";
const CONTEXT: &str = "panorama/layout/citadel_ui_context_menu_player.vxml_c";
const GUN: &str = "panorama/styles/ability_hud_elements/element_gun.vcss_c";
pub(super) const GUARDIAN: &str = "particles/trooper/tier1_boss_head_ambient.vpcf_c";
const PAGE: &str = include_str!("customlock.js");
const WIDGETS: &str = include_str!("cl_widgets.js");
const TIMERS: &str = include_str!("cl_timers.js");
/// Перевод: место в исходном скрипте 1.52 (байт), что там стоит, чем заменить.
const RUSSIAN: &str = include_str!("cl_ru.tsv");

fn resources(prog: Prog) -> R<vpk::Files> {
    use std::io::Cursor;
    let cache = format!("{}/cache/{ARCHIVE}", data());
    let bundled = format!("{}/{ARCHIVE}", lib());
    let mut bytes = fs::read(&bundled).or_else(|_| fs::read(&cache)).unwrap_or_default();
    let valid = |v: &[u8]| v.len() == 49_765_550 && crc32fast::hash(v) == 3_866_798_043;
    if !valid(&bytes) {
        bytes = http_bytes(DOWNLOAD, 600, &mut |n,_| prog("CustomLock 1.52", n as f64 / 49_765_550.0))?;
        if !valid(&bytes) { return Err("CustomLock: архив не соответствует версии 1.52 HUD Drag".into()); }
        fs::create_dir_all(format!("{}/cache",data())).map_err(|e| e.to_string())?;
        fs::write(&cache,&bytes).map_err(|e|e.to_string())?;
    }
    let mut zip=zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e|e.to_string())?;
    let mut pak=Vec::new();
    zip.by_name("pak73_dir.vpk").map_err(|e|e.to_string())?.take(134_566_551)
       .read_to_end(&mut pak).map_err(|e|e.to_string())?;
    if pak.len()!=134_566_550 || crc32fast::hash(&pak)!=3_943_223_582 {
        return Err("CustomLock: повреждён pak73".into());
    }
    vpk::read_bytes(&pak)
}

fn edit(src: &mut String, pattern: &str, patch: &str) -> R<()> {
    let p=src.find(pattern).ok_or_else(||format!("CustomLock: нет фрагмента {pattern}"))?;
    src.replace_range(p..p+pattern.len(),patch);
    Ok(())
}

// Change Hero goes above the bottom button list, worked out from the list's height alone: measuring Change Hero itself
// crept up 6px per Esc and gave up, and the game ignores `marginBottom = null`, so it stayed lifted under Play
const ESC_LIFT: &str = r#"function fixEscLayout() {
        var e = byId("EscapeMenu"), ch = e && e.FindChildTraverse("changehero"), so = e && e.FindChildTraverse("SubOptions");
        try { if (!valid(ch) || !valid(so) || !(so.actuallayoutheight > 0)) return; } catch (x) { return; }
        var need = Math.max(280, Math.round(132 + so.actuallayoutheight / (so.actualuiscale_y || 1) + 12));   // 132: the list's own bottom margin
        if (need !== escLift) log("Esc menu: Change Hero at " + need + "px, above the button list");
        escLift = need;
        setStyle(ch, "marginBottom", need + "px", "chLift");
    }
    "#;

// The game draws its logo and build number over every HUD window, so they're hidden while ours is open
const HIDE_LOGO: &str = r#"function gameLogo(show) {
        var p = byId("DefaultStatus");
        if (valid(p)) p.style.opacity = show ? "1" : "0";
    }
    "#;

fn part<'a>(src: &'a str, a:&str, b:&str) -> R<&'a str> {
    let start=src.find(a).ok_or_else(||format!("HUD++: нет начала {a}"))?;
    let end=src[start..].find(b).ok_or_else(||format!("HUD++: нет конца {b}"))?;
    Ok(&src[start..start+end])
}

fn widgets(hud:&vpk::Files) -> R<String> {
    let script=|s:&str| -> R<String> {
        let path=format!("panorama/scripts/{s}.vjs_c");
        let src=hud.get(&path).ok_or_else(||format!("HUD++: нет {s}"))?;
        let (_,bytes)=vres::blocks(src).into_iter().find(|(k,_)|k=="DATA").ok_or("HUD++: нет DATA")?;
        String::from_utf8(bytes).map_err(|e|e.to_string())
    };
    let map=script("clean_minimap")?;
    let rings=part(&map,"var rings = []","var EVENTS = [")?;
    let buys=script("hudpp_buys")?;
    let mut buys=part(&buys,"var HudppBuysPing;","HudppBuysPing = ping;")?.to_string();
    edit(&mut buys,"var shop = $.GetContextPanel();","var shop = HUD_P;")?;
    let old=part(&buys,"function hudRoot()","function seen(")?.to_string();
    edit(&mut buys,&old,"function hudRoot() { return HUD_P; }\n")?;
    buys.push_str("vasuCheck = check;\n})();");
    let bridge=part(&map,"var timers = null, spawners","var urn = null")?;
    Ok(format!("{}\n{}", WIDGETS.replace("__RINGS__",rings).replace("__BUYS__",&buys),
        TIMERS.replace("__BRIDGE__",bridge)))
}

#[cfg(test)]
fn translate(src:&str) -> R<String> {
    let (mut out,mut at)=(String::with_capacity(src.len()*5/4),0);
    for line in RUSSIAN.lines() {
        let mut row=line.split('\t');
        let (Some(pos),Some(was),Some(new))=(row.next().and_then(|p|p.parse::<usize>().ok()),row.next(),row.next()) else {
            return Err(format!("CustomLock: строка перевода {line}"));
        };
        if pos<at || !src.get(pos..).is_some_and(|s|s.starts_with(was)) {
            return Err(format!("CustomLock: перевод не подходит к скрипту: {was}"));
        }
        out.push_str(&src[at..pos]);
        out.push_str(new);
        at=pos+was.len();
    }
    out.push_str(&src[at..]);
    Ok(out)
}

fn patch(mut src:String, hud:&vpk::Files, opts:&Value) -> R<String> {
    let ru=opts["ru"]==true;
    src=cl_lang::build(&src,RUSSIAN,ru)?;
    cl_move::patch(&mut src)?;
    cl_perf::patch(&mut src)?;
    cl_discovery::patch(&mut src)?;
    let extra=PAGE.replace("__VASU_RU__",&opts["ru"].to_string())
        .replace("__VASU_VOICE__",&opts["voice"].to_string())
        .replace("__VASU_ZOOM__",&opts["zoom"].to_string())
        .replace("__VASU_CAMERA__",CAMERA_JS)
        .replace("__VASU_WIDGETS__",&widgets(hud)?);
    if extra.contains("__VASU_") || extra.contains("__RINGS__") || extra.contains("__BUYS__") || extra.contains("__BRIDGE__") {
        return Err("CustomLock: не все виджеты собраны".into());
    }
    edit(&mut src,"var DEF = {",&format!("var DEF = {{\n        vasu: {},",opts["defaults"]))?;
    edit(&mut src,"def.sounds = DEF.sounds;","def.sounds = DEF.sounds;\n        c.vasu = clone(cfg.vasu); def.vasu = clone(DEF.vasu);")?;
    edit(&mut src,r#"l.text = "CustomLock";"#,r#"l.text = "VASU+";"#)?;
    edit(&mut src,"onClick(escBtn, function () { if (winOpen()) closeWin(); else openWin(); });",
        r#"onClick(escBtn, function () { if (winOpen()) closeWin(); else openWin(tabDef(cfg.ui.lastTab) ? cfg.ui.lastTab : "vhud"); });"#)?;
    window(&mut src,opts)?;
    let esc=part(&src,"function fixEscLayout() {","function injectPlay() {")?.to_string();
    edit(&mut src,&esc,ESC_LIFT)?;
    edit(&mut src,"function closeWin() {",&format!("{HIDE_LOGO}function closeWin() {{\n        gameLogo(true);"))?;
    edit(&mut src,r#"layer.style.zIndex = "1030";"#,r#"gameLogo(false); layer.style.zIndex = "1030";"#)?;
    colours(&mut src,ru)?;
    edit(&mut src,"var PAGES = {};",&format!("var PAGES = {{}};\n{extra}\n"))?;
    edit(&mut src,"function applyAll(periodic) {",r#"function applyAll(periodic) { if (vasu) st("VASU+ settings",function () { vasu.apply(periodic); });"#)?;
    cl_lang::finish(&mut src)?;
    cl_light::patch(&mut src)?;
    cl_palette::patch(&mut src)?;
    cl_items::patch(&mut src)?;
    Ok(src.replace("Esc › CustomLock","Esc › VASU+").replace("Open CustomLock","Open VASU+"))
}

const WINDOW: &str = include_str!("cl_window.js");

fn swap(src:&mut String, from:&str, to:&str, new:&str) -> R<()> {
    let old=part(src,from,to)?.to_string();
    edit(src,&old,new)
}

// Окно в стиле старого HUD++: свои вкладки, шапка и ряд вкладок вместо верхней панели CustomLock
fn window(src:&mut String, opts:&Value) -> R<()> {
    let ru=opts["ru"]==true;
    let tabs:Vec<String>=PAGES.iter().map(|[id,r,e]| json!([id,if ru {r} else {e},"","VASU+"]).to_string()).collect();
    swap(src,"var TABS = [","function tabDef(id)",&format!("var TABS = [{}];\n    ",tabs.join(",\n        ")))?;
    swap(src,"function topSync() {","// Round 34","")?;
    swap(src,"function buildFrame(full) {","function pgHead()","")?;
    // The compact frame has its own tabs and no title labels. showPage still calls pgHead.
    swap(src,"function pgHead()","function pgScroller()", "function pgHead() { topSync(); }\n    ")?;
    swap(src,"function buildTop() {","// ---- search:",&WINDOW.replace("__VASU_RU__",&ru.to_string()))?;
    edit(src,"PG_W = 860","PG_W = 736")?;
    // Only restyle the ESC editor, leaving the game's HUD and floating widgets alone.
    edit(src,"function row(parent, title, desc) {","function row(parent, title, desc) { if (pg && pg.busy) return hudRow(parent, title, desc);")?;
    edit(src,"function section(p, t, first, desc) {","function section(p, t, first, desc) { if (pg && pg.busy) return hudSection(p, t, first, desc);")?;
    edit(src,"pg.at = Date.now(); pg.busy = true;",r#"pg.at = Date.now(); pg.busy = true;
        if (pg.f) { pg.f.reset = null; if (valid(pg.f.help)) pg.f.help.text = ""; }"#)?;
    edit(src,"function switchPill(parent, id, type) {","function switchPill(parent, id, type) { var classic = !!(pg && pg.busy);")?;
    edit(src,"b.style.backgroundColor = on ? T.accent : T.track;",r##"b.style.backgroundColor = classic ? (on ? "#5FE69E" : "#766B5B") : (on ? T.accent : T.track);
            if (classic) disc.style.backgroundColor = on ? "#10130D" : "#FFEFD7";"##)?;
    edit(src,"var b = switchPill(parent, id);","var b = switchPill(parent, id), classic = !!(pg && pg.busy);")?;
    edit(src,r##"b.style.backgroundColor = get() ? mix(T.accent, "#ffffff", 0.1) : T.ctlHi;"##,
        r##"b.style.backgroundColor = classic ? (get() ? "#86F2BA" : "#958877") : (get() ? mix(T.accent, "#ffffff", 0.1) : T.ctlHi);"##)?;
    edit(src,"function openMenu(key) {",r#"function openMenu(key) {
        var MENU_W = Math.min(650, Math.floor((scr().W - 24) / menuK()));"#)?;
    edit(src,r#"linkItems(mg, key, "");"#,r#"linkItems(mg, key, "");
            vasu.elementColours(mg, key, [key]);"#)?;
    edit(src,r#"if (ids.indexOf("music") >= 0 && !mus.linked)"#,r#"vasu.elementColours(m, key, ids);
        if (ids.indexOf("music") >= 0 && !mus.linked)"#)?;
    edit(src,r#"padding: "4px 28px 34px 28px" }, "cl_page""#,r#"padding: "4px 14px 34px 14px" }, "cl_page""#)?;
    edit(src,r#"t = tabDef(t) ? t : "home";"#,r#"t = tabDef(t) ? t : "vhud";"#)?;
    edit(src,r#"if (last || !IN_HUD) openPanel(last || "home");"#,r#"openPanel(last || "vhud");"#)?;
    edit(src,r#"if (cfg.ui.lastTab) { cfg.ui.lastTab = ""; saveSoon(); }"#,"")?;
    edit(src,"function goTo(t, what) {",r#"function goTo(t, what) {
        t = ({ timers: "vmap", overlays: "vmap", theme: "vcol", colours: "vcol", crosshair: "vxh" })[t] || t; if (!tabDef(t)) t = "vhud";"#)?;
    edit(src,r##"theme: "orange", custom: "#EC9719""##,r##"theme: "custom", custom: "#FF8FB0""##)?;
    edit(src,"var cfg = clone(DEF);","var cfg = vasuOff(clone(DEF));")?;
    edit(src,"function fromStore(o) {","function fromStore(o) { return vasuOff(fromStoreAll(o)); }\n    function fromStoreAll(o) {")?;
    // цвета, выбранные в приложении, — исходные: пока в игре не выбрали свои
    edit(src,r#"o[g.id] = { m: g.def, c: "" }; }); return o; }"#,&format!(
        "o[g.id] = {{ m: g.def, c: \"\" }}; }});\n        var mine = {}; Object.keys(mine).forEach(function (k) {{ o[k] = {{ m: \"custom\", c: mine[k] }}; }});\n        return o; }}",
        opts["groups"]))?;
    // первого запуска и «что нового» с их вкладками больше нет
    edit(src,"function newsMaybe() {","function newsMaybe() { return;")?;
    edit(src,r#"tourStart("spawned in the Hideout"); return;"#,"return;")
}

// Цвета способностей, прокачки и активных предметов выбираются по отдельности: цвет способностей предметы не трогает.
fn colours(src:&mut String, ru:bool) -> R<()> {
    // Air jump dots and the dash arc are separate. The arc is a clipped border.
    edit(src, r#"css: [["ability_hud_elements/element_charges", ".air_move_pip", "washColor", "a"]]"#,
        r#"dyn: 1, css: [["ability_hud_elements/element_charges", ".air_move_pip", "washColor", "a"],
                ["ability_hud_elements/element_charges", ".ability_element_charges .charge_fg", "borderColor", "a", "disabled draining"]]"#)?;
    edit(src, "function partOn(gid) { return modeOf(gid)",
        "function partOn(gid) { if (gid === \"hitmarker\" && cfg.vasu.hitTint) return false; return modeOf(gid)")?;
    let (label,desc)=if ru {("Активные предметы","Плитки активных предметов рядом со способностями")} else {("Active items","The tiles of your active items, beside the abilities")};
    edit(src,"function isItemSlot(q) { return !cfg.abItems && !isAbility(q); }","function isItemSlot(q) { return !isAbility(q); }")?;
    edit(src,r#"css: [["hud_abilities", ".ability_key_container", "washColor", "a"]]"#,
        r##"css: [1, 2, 3, 4].map(function (i) { return ["hud_abilities", "#slot_signature_" + i + " .ability_key_container", "washColor", "a"]; })"##)?;
    edit(src,r#""ability_key_container").map("#,r#""ability_key_container").filter(isAbility).map("#)?;
    edit(src,"var GROUP = {}; GROUPS.forEach",&format!(
        "GROUPS.splice(4, 0, {{ id: \"actives\", area: GROUPS[0].area, label: {}, desc: {}, role: \"meaning\", def: \"game\", pk: \"a\", game: \"#e8e4ea\" }});\n    var GROUP = {{}}; GROUPS.forEach",
        json!(label),json!(desc)))?;
    edit(src,"badge: function () {",ACTIVE_ITEMS)
}

const ACTIVE_ITEMS: &str = r#"actives: function () {
            var roots = ["AbilitiesContainer", "ActiveAbilitiesMenu", "HeldAbilitiesMenu", "hud_passive_items"].map(function (id) { return byId(id); }).filter(function (p) { return valid(p); }), out = [], seen = [];
            [["ability_bg", "washColor", "ringw"], ["ability_ring", "washColor", "ringw"], ["ability_image", "washColor", "icon"], ["abilityImageBackground", "backgroundColor", "tile"]].forEach(function (q) {
                roots.forEach(function (root) {
                    byClass(root, q[0]).forEach(function (p) {
                        if (isAbility(p) || seen.indexOf(p) >= 0) return;
                        seen.push(p); out.push([p, q[1], q[2], null]);
                    });
                });
            });
            return out;
        },
        badge: function () {"#;

/// Вкладки окна: id страницы и название на двух языках. «Музыка» — страница самого CustomLock.
const PAGES: [[&str;3];9] = [
    ["vhud","HUD","HUD"],
    ["vtop","Верх","Top bar"],
    ["vmap","Карта","Map"],
    ["vxh","Прицел","Crosshair"],
    ["vdmg","Урон","Damage"],
    ["vcam","FOV","FOV"],
    ["vcol","Цвета","Colours"],
    ["vvoice","Тайминги","Timers"],
    ["music","Музыка","Music"],
];

// Свои цвета из приложения для групп CustomLock: способности, прокачка, стамина, патроны
fn group_colours(s:&Sel) -> Value {
    let mut out=serde_json::Map::new();
    if !st(s,"col.colSo").is_empty() { out.insert("souls".into(),st(s,"col.colSo").into()); }
    if b(s,"theme") {
        for (group,key) in [("abilities","theme.abil"),("pips","theme.points"),("stamina","theme.stam"),("ammo","theme.ammo")] {
            let colour=st(s,key);
            if !colour.is_empty() { out.insert(group.into(),colour.into()); }
        }
    }
    out.into()
}

fn options(s:&Sel, zoom:Option<f64>) -> Value {
    let voice=b(s,"voice");
    let colour=|k:&str,game:&str| Some(st(s,k)).filter(|c|!c.is_empty()).unwrap_or(game).to_owned();
    let mut out=json!({
        "ru":!crate::i18n::en(), "zoom":zoom.is_some(), "voice":voice,
        "defaults":{
            "camFov":if b(s,"fov.auto"){1.75}else{f(s,"fov").clamp(1.75,5.0)},
            "camZoom":zoom.unwrap_or(3.5), "lang":"",
            "dmgMode":match st(s,"hud") {"hidden"=>2,"vanilla"=>0,_=>1},
            "dmgSize":s.get("dmg.size").and_then(Value::as_i64).unwrap_or(100).clamp(30,300),
            "dmgStill":b(s,"dmg.still"),"ammoCur":100,"ammoMax":100,
            "names":b(s,"hud.names"),"buys":b(s,"hud.buys"),"missing":b(s,"hud.missing"),
            "rings":b(s,"hud.rings"),"mmult":b(s,"hud.mmult"),
            "voice":voice,"lead":s.get("voice.lead").and_then(Value::as_i64).unwrap_or(20),
            "v120":bd(s,"voice.120",true),"v180":bd(s,"voice.180",true),
            "v300":bd(s,"voice.300",true),"v480":bd(s,"voice.480",true)
        },
        "rect":b(s,"hpbar_rect"),
        "orb":st(s,"col.orb"),
        "groups":group_colours(s)
    });
    let Value::Object(own)=json!({
        "mmBar":cl_styles::BARS.iter().position(|&v|v==st(s,"mm.bar")).unwrap_or(1),
        "mmF":colour("col.mmF","#FFFFFF"),"mmE":colour("col.mmE","#FF0000"),"mmClean":b(s,"mm.clean"),
        // Прицел: числа по умолчанию из hudpp_settings, выключатели из приложения.
        "xh":bd(s,"hud.xh",true),"xFlash":b(s,"hud.xflash"),"xLines":!b(s,"hud.xnolines"),"xGlow":b(s,"hud.xglow"),
        "xStyle":7,"xDot":50,"xDotOp":100,"xDur":0.1,"xScale":100,"xGap":9,"xWidth":2,"xLength":6,
        "xBorder":0,"xOp":100,"xBorderOp":0,"xColor":"#FFFFFF","xBody":"#FFFFFF","xHead":"#FFFF00",
        // Пусто = цвет игры.
        "cT1":"","cT2":"","cB1":"","cB2":"","cLv":st(s,"col.colLv"),"cKs":"","cSi":"","cRl":"",
        "hitTint":false, "orbTint":st(s,"col.orb"), "flashTint":st(s,"col.flash"),
        "element_g_stats":"","element_g_damage":"","element_music":"",
        "element_itemcd":"","mmRunes":true,"mmRift":true,"mmBoss":true
    }) else {unreachable!()};
    out["defaults"].as_object_mut().unwrap().extend(own);
    out
}

// In the CustomLock mode a manual copy must not take priority in autofix.
// Keep its enabled flag on disk so switching back is lossless.
pub(super) fn standalone(store:&mods::Store,e:&Value)->bool {
    store.paths(e).iter().any(|p|p==SCRIPT || p=="panorama/scripts/hudpp_menu.vjs_c")
}

pub(super) fn reserved(p:&str)->bool {
    matches!(p,CONTEXT | GUN | GUARDIAN | HP_STYLE |
        cl_perf::HUD | cl_perf::RATE | cl_perf::STATS | cl_perf::STYLE |
        "panorama/layout/hud_minimap.vxml_c" | "panorama/layout/citadel_dashboard_footer_bar.vxml_c" |
        "panorama/layout/team_chat_status.vxml_c" | "panorama/layout/hud_modifiers_entry_center.vxml_c" |
        "panorama/layout/ability_hud_elements/element_progress_bar_text.vxml_c" |
        "panorama/styles/hud_escape_menu.vcss_c" | "panorama/styles/citadel_hud_top_bar.vcss_c" |
        "panorama/styles/hud_minimap.vcss_c" | "panorama/styles/hud.vcss_c" |
        "panorama/scripts/voice_boost.vts_c" | "sounds/graphs/citadel_voip.vmix_c")
}

pub(super) fn plan<'a>(eng:&'a Engine, sel:&'a Sel, prog:Prog<'a>, zoom:Option<f64>, active:&[Value]) -> (String,Build<'a>,String) {
    let store=eng.store();
    let provider=|path:&str, kind:&str| mods::Store::order(active).into_iter().find(|e|
        store.kept(e).contains(path) && !store.dropped(active,e,eng.autofix()).contains(path)
        && mods::s(e,"name").to_ascii_lowercase().replace([' ', '_'],"").contains(kind)
    ).map(|e|store.path(e));
    let rank=provider(CONTEXT,"showrank");
    let hit=provider(GUN,"hitmarker");
    let get=|file:Option<String>, path:&str| -> R<Option<Vec<u8>>> {
        match file {
            None=>Ok(None),
            Some(p)=>Ok(vpk::read(&p)?.remove(path))
        }
    };
    let game=format!("{}/pak01_dir.vpk",eng.citadel);
    let opts=options(sel,zoom);
    let mut hasher=crc32fast::Hasher::new();
    for v in [PAGE,WINDOW,WIDGETS,TIMERS,RUSSIAN,include_str!("customlock.rs"),include_str!("cl_styles.rs"),include_str!("cl_move.rs"),
        include_str!("cl_perf.rs"),include_str!("cl_discovery.rs"),include_str!("cl_light.rs"),
        include_str!("cl_palette.rs"),include_str!("cl_palette.js"),include_str!("cl_upgrade.js"),
        include_str!("cl_items.rs"),include_str!("cl_items.js"),
        include_str!("cl_runtime.js"),include_str!("../layouts.rs"),
        include_str!("cl_lang.rs"),include_str!("cl_lang.js"),include_str!("../engine.rs"),include_str!("../souls.rs"),&opts.to_string()] {
        hasher.update(v.as_bytes());
    }
    for path in [Some(&game),rank.as_ref(),hit.as_ref()].into_iter().flatten() {
        hasher.update(Path::new(path).file_name().unwrap_or_default().as_encoded_bytes());
        if let Ok(m)=fs::metadata(path) {
            let time=m.modified().ok().and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok());
            hasher.update(format!("{}:{:?}",m.len(),time.map(|t|t.as_secs())).as_bytes());
        }
    }
    let key=format!("customlock152|{:x}|{}",hasher.finalize(),eng.part0("hud.vpk")["crc"]);
    let build=move |dst:&str| {
        let mut files=resources(prog)?;
        let mut hud=vpk::read(&eng.get_pack_vpk("hud.vpk",Some(prog))?)?;
        let js=files.get(SCRIPT).ok_or("CustomLock: нет скрипта")?;
        let js=vres::edit_data(js,|src|patch(src,&hud,&opts))?;
        files.insert(SCRIPT.into(),js);
        cl_perf::add(&mut files,&hud,&game)?;
        cl_styles::add(&mut files,&mut hud,sel,get(rank.clone(),CONTEXT)?,get(hit.clone(),GUN)?)?;
        if !st(sel,"col.orb").is_empty() {
            files.extend(crate::souls::pack(&game,rgb(st(sel,"col.orb")))?);
        }
        vpk::write(dst,&files)
    };
    (key,Box::new(build),"VASU+ · CustomLock 1.52 · HUD++".into())
}

#[test]
fn russian_table_fits_its_script() {
    // Скрипт, в котором на каждом нужном месте стоит ожидаемая строка, а между ними пробелы.
    let mut src=String::new();
    for line in RUSSIAN.lines() {
        let row:Vec<_>=line.split('\t').collect();
        assert_eq!(row.len(),3,"{line}");
        let pos:usize=row[0].parse().unwrap();
        assert!(pos>=src.len(),"место занято: {line}");
        src.push_str(&" ".repeat(pos-src.len()));
        src.push_str(row[1]);
    }
    let out=translate(&src).unwrap();
    assert!(out.contains("Перезарядка предметов") && !out.contains("Item cooldowns"));
    assert!(translate(&src[1..]).is_err());
    // "Chat" это ещё и имя игровой панели: в четырёх местах его переводить нельзя.
    assert_eq!(RUSSIAN.lines().filter(|l|l.ends_with("\t\"Chat\"\t\"Chat\"")).count(),4);
}

#[test]
fn only_reserve_shared_hud_files() {
    assert!(reserved(GUN) && reserved(CONTEXT) && reserved(GUARDIAN));
    assert!(!reserved("panorama/layout/citadel_hud_top_bar_player.vxml_c"));
    assert!(!reserved("panorama/images/heroes/hornet_card_psd.vtex_c"));
}

#[test]
#[ignore = "isolated VASU_APP / MYLOCK_DATA profile with CustomLock and game resources"]
fn customlock_staged_build() {
    init_paths();
    crate::i18n::init();
    let base=data();
    assert!(Path::new(&base).join("customlock.staging").is_file());
    let eng=Engine::new();
    let mut sel=eng.state["applied"].as_object().unwrap().clone();
    let previous=sel.clone();
    sel.insert("customlock".into(),true.into());
    let log=|_:&str,_:f64|{};
    let old=eng.plan(&previous,&log);
    let new=eng.plan(&sel,&log);
    let mut changes=Map::new();
    for slot in eng.managed_slots() {
        let before=old.get(&slot);
        let after=new.get(&slot);
        // A weapon script can change even when switching HUD modes would keep that weapon.
        let installed=eng.state["owned"][slot.to_string()]["key"].as_str();
        let update_script=after.is_some_and(|s| (s.0.contains("vin_akella/scope_") || s.0.contains("|plus-idle") || s.0.contains("|builds-idle")) && Some(s.0.as_str())!=installed);
        if before.map(|s|&s.0)==after.map(|s|&s.0) && slot!=1 && !update_script {continue;}
        let Some((key,build,label))=after else {changes.insert(slot.to_string(),Value::Null);continue};
        let dst=format!("{base}/pak{slot:02}_dir.vpk");
        println!("pak{slot} {label}");
        build(&dst).unwrap();
        let (added,lost)=eng.fix_layouts(&dst,true).unwrap();
        println!("layout fixes {added}, removed {lost}");
        assert_eq!(lost,0);
        assert_eq!(eng.fix_layouts(&dst,false).unwrap(),(0,0));
        changes.insert(slot.to_string(),json!({"key":key,"crc":fcrc(&dst).unwrap()}));
    }
    let files=vpk::read(&format!("{base}/pak01_dir.vpk")).unwrap();
    let native=resources(&log).unwrap();
    for path in ["panorama/layout/ability_hud_elements/element_progress_bar_text.vxml_c",
        "panorama/styles/ability_hud_elements/element_progress_bar_text.vcss_c",
        "panorama/layout/hud_modifiers_entry_center.vxml_c"] {
        assert!(native.contains_key(path) && files.get(path)==native.get(path), "CustomLock layout changed: {path}");
    }
    assert!(!files.contains_key("panorama/styles/hudpp_oldbars.vcss_c"));
    for k in [SCRIPT,CONTEXT,GUN,GUARDIAN,"panorama/layout/hud_minimap.vxml_c","panorama/layout/citadel_dashboard_footer_bar.vxml_c"] {
        assert!(files.contains_key(k),"{k}");
    }
    for k in [cl_perf::HUD,cl_perf::RATE,cl_perf::STYLE,cl_perf::STATS] {
        assert!(reserved(k) && files.contains_key(k),"{k}");
    }
    for k in ["panorama/scripts/hudpp_hud.vjs_c","panorama/scripts/hudpp_menu.vjs_c","panorama/layout/hud_escape_menu.vxml_c"] {
        assert!(!files.contains_key(k),"{k}");
    }
    let mut reversed=sel.clone();
    if let Some(old) = previous.get("customlock") {
        reversed.insert("customlock".into(),old.clone());
    } else {
        reversed.remove("customlock");
    }
    let restored=eng.plan(&reversed,&log);
    assert!(restored.iter().map(|(n,v)|(n,&v.0)).eq(old.iter().map(|(n,v)|(n,&v.0))));
    fs::write(format!("{base}/cl-plan.json"),serde_json::to_vec_pretty(&changes).unwrap()).unwrap();
}
