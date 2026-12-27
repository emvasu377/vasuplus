//! Одна и та же вещь героя (скин, звук, эффект) работает из одного мода: включили в одном, в остальных она выключается.
//! Сверяем по файлам: перекраска волос и сам скин друг другу не мешают.
use crate::{app::Main, engine::{self, b, bd, st, Sel}, mods, vpk};
use std::collections::BTreeSet;

type Files = BTreeSet<String>;

/// Встроенные моды с одним тумблером: ключ, герой, файл в lib. Виндикта разобрана на части в vin_pieces.
const OWN: [(&str, &str, &str); 4] = [
    ("mod.haze", "haze", "haze_model.vpk"),
    ("mod.haze.voice", "haze", "haze_voice.vpk"),
    ("mod.venator", "priest", "venator.vpk"),
    ("mod.violet", "artist", "violet.vpk"),
];

fn lib_files(file: &str) -> Files {
    let v = vpk::names(&format!("{}/{file}", engine::lib())).unwrap_or_default();
    v.into_iter().filter(|p| matches!(mods::part_of(p), "skin" | "sound")).collect()
}

/// Что сейчас включено у встроенной Виндикты: ключ и файлы, которые он меняет.
fn vin_pieces(s: &Sel) -> Vec<(&'static str, Files)> {
    let only = |file: &str, part: &str| lib_files(file).into_iter().filter(|p| mods::part_of(p) == part).collect::<Files>();
    match st(s, "vin") {
        "old" => vec![("vin.skin", only("vin_old.vpk", "skin")), ("vin.fire", only("vin_old.vpk", "sound"))],
        "burden" => {
            let ult = |scope: bool| lib_files("vin_ult_izanagi.vpk").into_iter().filter(|p| p.contains("_scope_") == scope).collect::<Files>();
            let mut v = vec![];
            if st(s, "vin.skin") == "makiatto" { v.push(("vin.skin", only("vin_core.vpk", "skin"))); }
            match st(s, "vin.fire") {
                "izanagi" => v.push(("vin.fire", lib_files("vin_fire_izanagi.vpk"))),
                "m4a1s" => v.push(("vin.fire", lib_files("vin_fire_alt.vpk"))),
                _ => {}
            }
            if b(s, "vin.reload") { v.push(("vin.reload", lib_files("vin_reload_izanagi.vpk"))); }
            if bd(s, "vin.aim", b(s, "vin.ult")) { v.push(("vin.aim", ult(true))); }
            if b(s, "vin.ult") { v.push(("vin.ult", ult(false))); }
            v
        }
        _ => vec![],
    }
}

/// «Старый» целиком в одном файле: чтобы выключить часть, переводим его в Burden с теми же скином и выстрелами.
pub fn unfold_old(s: &mut Sel) {
    if st(s, "vin") == "old" {
        for (k, v) in [("vin", "burden"), ("vin.skin", "makiatto"), ("vin.fire", "m4a1s")] { s.insert(k.into(), v.into()); }
        for k in ["vin.reload", "vin.aim", "vin.ult"] { s.insert(k.into(), false.into()); }
    }
}

/// Выключает у встроенных модов героя то, что меняет files.
fn own_yield(s: &mut Sel, hero: &str, files: &Files, vin: bool) -> bool {
    let mut off = false;
    for (key, _, file) in OWN.iter().filter(|o| o.1 == hero) {
        if b(s, key) && mods::same_thing(lib_files(file).iter(), files) {
            s.insert((*key).into(), false.into());
            off = true;
        }
    }
    if vin && hero == "hornet" {
        let hit: Vec<&str> = vin_pieces(s).into_iter().filter(|(_, f)| mods::same_thing(f.iter(), files)).map(|x| x.0).collect();
        if !hit.is_empty() {
            unfold_old(s);
            off = true;
        }
        for k in hit {
            s.insert(k.into(), if matches!(k, "vin.skin" | "vin.fire") { "std".into() } else { false.into() });
        }
    }
    off
}

/// Мод (или его часть) включили: у остальных модов героя то же самое выключается. true: задеты встроенные моды.
pub fn item_on(m: &mut Main, id: &str, part: Option<&str>) -> bool {
    let Some(e) = m.eng.items().iter().find(|e| mods::s(e, "id") == id && mods::enabled(e)).cloned() else { return false };
    let hero = mods::s(&e, "hero");
    if hero.is_empty() {
        return false;
    }
    let store = m.eng.store();
    let files: Files = store.kept(&e).into_iter().filter(|p| part.is_none_or(|k| mods::part_key(&e, p) == k)).collect();
    // файлы одной страницы GameBanana дополняют друг друга
    let same = |o: &serde_json::Value, k: &str| !mods::s(&e, k).is_empty() && mods::s(o, k) == mods::s(&e, k);
    for name in store.yield_to(m.eng.items_mut(), hero, &files, &|o| mods::s(o, "id") == id || same(o, "gb")) {
        m.log(format!("«{}» включён, то же самое выключено в «{name}»", mods::s(&e, "name")));
    }
    // у AKella и встроенной Виндикты свой разбор по частям, в akella.rs
    let own = own_yield(&mut m.sel, hero, &files, !mods::is_akella(&e));
    if own {
        m.eng.state["sel"] = serde_json::Value::Object(m.cur_sel());
    }
    own
}

/// Включили встроенный мод: то же самое выключается в скачанных.
pub fn own_on(m: &mut Main, key: &str) {
    let on: Vec<(&str, Files)> = if key == "vin" || key.starts_with("vin.") {
        vin_pieces(&m.sel).into_iter().filter(|x| key == "vin" || x.0 == key).map(|x| ("hornet", x.1)).collect()
    } else {
        OWN.iter().filter(|o| o.0 == key && m.b(key)).map(|o| (o.1, lib_files(o.2))).collect()
    };
    let store = m.eng.store();
    let mut off = false;
    for (hero, files) in on {
        off |= !store.yield_to(m.eng.items_mut(), hero, &files, &mods::is_akella).is_empty();
    }
    if off {
        m.mods_changed();
    }
}

/// Поставить в игру после включения мода; own: задеты и встроенные.
pub fn apply(m: &mut Main, own: bool) {
    if own {
        m.mods_changed();
        m.apply_builtin();
    } else {
        m.apply_mods();
    }
}

#[cfg(test)]
#[test]
#[ignore = "нужна папка lib: VASU_APP"]
fn own_parts_yield() {
    engine::init_paths();
    let mut s = engine::default_sel();
    s.insert("mod.haze".into(), true.into());
    s.insert("mod.haze.voice".into(), true.into());
    let skin: Files = ["models/heroes_staging/haze/haze.vmdl_c".to_string()].into();
    assert!(own_yield(&mut s, "haze", &skin, true));
    assert_eq!((s["mod.haze"].clone(), s["mod.haze.voice"].clone()), (false.into(), true.into()));
    // «Старый»: чужие выстрелы убирают только звук, скин Makiatto остаётся
    s.insert("vin".into(), "old".into());
    assert!(own_yield(&mut s, "hornet", &lib_files("vin_fire_alt.vpk"), true));
    assert_eq!((st(&s, "vin"), st(&s, "vin.skin"), st(&s, "vin.fire"), b(&s, "vin.ult")), ("burden", "makiatto", "std", false));
    // Burden: выстрел ульты не трогает прицеливание
    s.insert("vin.ult".into(), true.into());
    s.insert("vin.aim".into(), true.into());
    let ult = vin_pieces(&s).into_iter().find(|x| x.0 == "vin.ult").unwrap().1;
    assert!(!ult.is_empty() && own_yield(&mut s, "hornet", &ult, true));
    assert_eq!((b(&s, "vin.ult"), b(&s, "vin.aim"), st(&s, "vin.skin")), (false, true, "makiatto"));
}
