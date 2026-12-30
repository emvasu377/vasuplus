//! AKella is a regular user mod. The two Vindicta cards arbitrate only
//! overlapping model, sound and scope slots. Classic zoom settings are never overwritten.
use crate::{app::Main, engine::{self, Sel, st, b, bd}, mods, ui::*};
use egui::Ui;
use serde_json::Value;

const KEYS: [&str; 5] = ["skin","fire","reload","aim","ult"];
pub const SCOPES: [(&str,&str);5] = [
    ("scope_std","Виндикта"),
    ("scope_A","A · Искра"), ("scope_B","B · Мотылёк"),
    ("scope_C","C · Затмение"), ("scope_D","D · Шип"),
];
pub const SCOPE_FILES: [&str;4] = [
    "panorama/images/hud/crosshair/scope_common_psd.vtex_c",
    "panorama/layout/hud_screen_effects_scope.vxml_c",
    "panorama/scripts/vindicta_scope_fov/vindicta_scope_fov.vjs_c",
    "panorama/styles/hud_screen_effects_scope.vcss_c",
];

pub fn files(id:&str) -> &'static [&'static str] {
    // Standard uses the original game texture; the same layout applies the 1.25 preset.
    if id=="scope_std" {&SCOPE_FILES[1..]} else {&SCOPE_FILES}
}

// Store just the selected part in the profile. Its key also invalidates the VPK cache.
pub fn scope(e:&Value) -> Option<&'static str> {
    if !mods::is_akella(e) {return None}
    SCOPES.iter().find(|(key,_)|e["parts"][*key]==true).map(|x|x.0)
}

fn set_scope(e:&mut Value, key:&str) {
    if let Some(p)=e["parts"].as_object_mut() {
        for (id,_) in SCOPES {
            p.remove(id);
            if id==key {p.insert(id.into(),true.into());}
        }
    }
}

fn choose_akella(s:&mut Sel, e:&Value) {
    let on = |k:&str| e["parts"][k].as_bool() == Some(true);
    if !mods::enabled(e) {return}
    if st(s,"vin")=="old" && (scope(e).is_some() || KEYS.iter().any(|k| on(k))) {
        crate::solo::unfold_old(s);
    }
    if on("skin") {s.insert("vin.skin".into(),"std".into());}
    if on("fire") {s.insert("vin.fire".into(),"std".into());}
    let aim=bd(s,"vin.aim",b(s,"vin.ult"));
    if on("ult") && !s.contains_key("vin.aim") {s.insert("vin.aim".into(),aim.into());}
    for k in ["reload","aim","ult"] {
        if on(k) {s.insert(format!("vin.{k}"),false.into());}
    }
}

fn choose_classic(s:&Sel, e:&mut Value, key:&str) -> bool {
    if !mods::enabled(e) {return false}
    let old=st(s,"vin")=="old";
    let main=key=="vin";
    let mut changed=false;
    if scope(e).is_some() && ((main && old) ||
        (st(s,"vin")=="burden" && matches!(key,"vin.scope"|"vin.zoom"|"vin.zoom.std"))) {
        set_scope(e,"");
        changed=true;
    }
    for k in KEYS {
        let setting=format!("vin.{k}");
        if !main && key!=setting {continue}
        let preferred=match k {
            "skin" => st(s,"vin.skin")=="makiatto",
            "fire" => matches!(st(s,"vin.fire"),"izanagi"|"m4a1s"),
            "aim" => bd(s,"vin.aim",b(s,"vin.ult")),
            _ => b(s,&setting)
        };
        if ((main && old) || (preferred && (!main || st(s,"vin")=="burden"))) && e["parts"][k]==true {
            e["parts"][k]=false.into();
            changed=true;
        }
    }
    if changed && !e["parts"].as_object().is_some_and(|o|o.values().any(|v|v==true)) {
        e["enabled"]=false.into();
    }
    changed
}

pub fn classic(m:&mut Main,key:&str) {
    if !matches!(key,"vin"|"vin.skin"|"vin.fire"|"vin.reload"|"vin.ult"|"vin.aim"|"vin.scope"|"vin.zoom"|"vin.zoom.std") {return}
    if let Some(e)=m.eng.items_mut().iter_mut().find(|e|mods::is_akella(e)) {
        if choose_classic(&m.sel,e,key) {m.mods_changed();}
    }
}

pub fn update(m:&mut Main, active:bool, part:Option<(&str,bool)>) {
    let Some(e)=m.eng.items_mut().iter_mut().find(|e|mods::is_akella(e)) else {return};
    e["enabled"]=active.into();
    if let Some((k,on))=part {
        if SCOPES.iter().any(|x|x.0==k) {
            set_scope(e,if on {k} else {""});
        } else {e["parts"][k]=on.into();}
        if !e["parts"].as_object().is_some_and(|v|v.values().any(|b|b==true)) {
            e["enabled"]=false.into();
        }
    } else if active && !e["parts"].as_object().is_some_and(|v|v.values().any(|b|b==true)) {
        e["parts"]["skin"]=true.into();
    }
    choose_akella(&mut m.sel,e);
    let id=mods::s(e,"id").to_string();
    if part.is_none_or(|p|p.1) {crate::solo::item_on(m,&id,part.map(|p|p.0));}
    m.eng.state["sel"]=Value::Object(m.cur_sel());
    m.mods_changed();
    m.apply_builtin();
}

fn plays(ui:&mut Ui,e:&Value,key:&str) {
    let Some(samples)=e["samples"][key].as_array() else {return};
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Послушать",13.0,MUT));
        for sample in samples {
            let name=mods::s(sample,"file");
            if !name.ends_with(".mp3") || !name.bytes().all(|v| v.is_ascii_alphanumeric() || b"._-".contains(&v)) {continue}
            let title=mods::s(sample,"title");
            if btn(ui,&format!("▶ {title}")).clicked() {
                let res=std::fs::read(format!("{}/vin_akella/{name}",engine::lib())).map_err(|e|e.to_string())
                    .and_then(|v|crate::audio::play_raw("mp3",&v));
                if let Err(err)=res {crate::app::msg_err(&err);}
            }
        }
        if btn(ui,"■ Стоп").clicked() {crate::audio::stop();}
    });
}

/// Тумблер с подписью слева; раскладка карточки идёт справа налево.
fn part_switch(ui:&mut Ui,label:&str,on:&mut bool)->bool {
    let hit=switch(ui,on);
    ui.label(t(label,13.0,if *on {TXT} else {MUT}));
    ui.add_space(12.0);
    hit
}

pub fn page(m:&mut Main,ui:&mut Ui,e:&Value) {
    let dir=format!("{}/vin_akella",engine::lib());
    let gallery=|files:&[&str]| files.iter().map(|f|format!("{dir}/{f}")).filter(|p|std::path::Path::new(p).is_file()).collect::<Vec<_>>();
    let mut active=mods::enabled(e);
    let mut toggle=false;
    let mut change=None;
    m.card(ui,Card::new("AKella Vindicta","При включении заменяются только совпадающие части другого мода Виндикты. Настройки обычной Виндикты сохраняются."),None,|_,ui,right|{
        if right {toggle=switch(ui,&mut active);}
        else {ui.label(t(format!("pak{:02}   ·   {}",mods::slot(e),if active {"Включено"} else {"Выключено"}),13.0,ACCT));}
    });
    for (key,label,desc,fx) in [
        ("skin","Облик и оружие","Короткая стрижка, бомбер и винтовка с инкрустацией.",""),
        ("fire","Выстрелы","Винтовка · Youjo Senki",""),
        ("reload","Перезарядка","Звук взвода и затвора · Youjo Senki",""),
        ("aim","Прицеливание","Вход в прицел и выход из него.",""),
        ("stake","1  ·  Кол","Звук броска и цвет цепи.","ivory1"),
        ("flight","2  ·  Полёт","Взлёт · Youjo Senki",""),
        ("crow","3  ·  Ворон","Взмах крыльев и цвет оперения.","ivory3"),
        ("ult","4  ·  Ульта","Прицельный выстрел · Youjo Senki",""),
    ] {
        if key=="stake" {
            let previous=scope(e);
            m.card(ui,Card::new("Прицел ульты · 1,25","Стандартная сетка Виндикты и четыре варианта AKella. Нажмите на картинку для просмотра, на название для выбора."),None,|_,ui,right|{
                if right {
                    let mut on=previous.is_some();
                    if !active {ui.disable();}
                    if part_switch(ui,"Прицел",&mut on) {change=Some((previous.unwrap_or("scope_std"),on));}
                    return
                }
                ui.add_space(7.0);
                let cols=if ui.available_width()>=635.0 {5} else {3};
                let w=(ui.available_width()/cols as f32-12.0).clamp(120.0,350.0);
                for row in SCOPES.chunks(cols) {
                    ui.horizontal(|ui| {
                        for (id,title) in row {
                            ui.vertical(|ui| {
                                ui.set_width(w);
                                let path=if *id=="scope_std" {format!("{}/prev_scope_std.png",engine::lib())} else {format!("{dir}/{id}.jpg")};
                                shot(ui,&path,egui::vec2(w,w*9.0/16.0));
                                let mut chosen=previous==Some(*id);
                                ui.add_enabled_ui(active,|ui| {
                                    if chip(ui,title,&mut chosen,w) && chosen {change=Some((*id,true));}
                                });
                            });
                        }
                    });
                }
            });
        }
        let has=|k:&str| !k.is_empty() && e["parts"].get(k).is_some();
        if !has(key) && !has(fx) && !e["samples"][key].is_array(){continue}
        let mut on=e["parts"][key].as_bool().unwrap_or(false);
        let mut ivory=e["parts"][fx].as_bool().unwrap_or(false);
        m.card(ui,Card::new(label,desc),None,|m,ui,right|{
            if right {
                // весь мод выключен: тумблеры частей бледные и не нажимаются
                if !active {ui.disable();}
                if has(fx) && part_switch(ui,"Слоновая кость",&mut ivory){change=Some((fx,ivory));}
                if has(key) && part_switch(ui,if key=="skin" {"Скин"} else {"Звук"},&mut on){change=Some((key,on));}
            } else {
                if key=="skin"{m.pictures(ui,gallery(&["Model.jpg","Rifle.jpg","Motion.jpg"]));}
                if has(fx){
                    m.pictures(ui,gallery(&[&format!("{fx}.jpg")]));
                    ui.label(t(e["captions"][fx].as_str().unwrap_or("Превью эффекта"),12.0,MUT));
                }
                plays(ui,e,key);
            }
        });
    }
    if toggle || change.is_some(){update(m,active,change);}
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn akella_scope_preserves_classic_settings() {
        let mut e=json!({"edition":"emvasu.akella","hero":"hornet","enabled":true,"parts":{"skin":true,"flight":false}});
        let mut s=json!({"vin":"off","vin.scope":"cross","vin.zoom":1.55,"vin.zoom.std":false}).as_object().unwrap().clone();
        for (id,_) in SCOPES {
            set_scope(&mut e,id);
            choose_akella(&mut s,&e);
            assert_eq!(scope(&e),Some(id));
            assert_eq!(e["parts"].as_object().unwrap().len(),3);
            assert_eq!(s["vin"],"off");
            assert_eq!(s["vin.zoom"],1.55);
            assert_eq!(s["vin.scope"],"cross");
        }
        s.insert("vin".into(),"burden".into());
        assert!(choose_classic(&s,&mut e,"vin.zoom"));
        assert_eq!(scope(&e),None);
        assert_eq!(e["parts"],json!({"skin":true,"flight":false}));
    }

    #[test]
    #[ignore = "requires an isolated profile with AKella and its library"]
    fn akella_scope_variants() {
        use crate::vpk;
        engine::init_paths();
        let data=engine::data();
        assert!(std::path::Path::new(&data).join("akella.staging").is_file());
        let mut eng=engine::Engine::new();
        let mut sel=eng.state["applied"].as_object().unwrap().clone();
        sel.insert("vin".into(),"off".into());
        let i=eng.items().iter().position(mods::is_akella).unwrap();
        let slot=mods::slot(&eng.items()[i]);
        let mut seen=std::collections::HashSet::new();
        let mut origin=None;
        let mut report=json!({});
        for id in ["original","scope_std","scope_A","scope_B","scope_C","scope_D","restore"] {
            set_scope(&mut eng.items_mut()[i],id);
            let live=scope(&eng.items()[i]).is_some();
            let plan=eng.plan(&sel,&|_,_|{});
            assert!(!plan.contains_key(&engine::SLOT_VIN));
            let (key,build,_)=plan.get(&slot).unwrap();
            if id!="restore" {assert!(seen.insert(key.clone()));}
            let out=format!("{data}/{id}.vpk");
            build(&out).unwrap();
            let mut f=vpk::read(&out).unwrap();
            assert_eq!(SCOPE_FILES.iter().filter(|p|f.contains_key(**p)).count(),if live {files(id).len()}else{0});
            report[id]=json!({"key":key,"crc":engine::fcrc(&out).unwrap(),"signature":[mods::Store::signature(eng.items()),eng.autofix()]});
            if live {
                let js=String::from_utf8_lossy(&f[SCOPE_FILES[2]]);
                assert!(js.contains("SCOPE_ASPECT = 1.2500;") && js.contains("VasuFov"));
                assert_eq!(js.contains("VasuZoom"), b(&sel,"customlock"));
                assert_eq!(key.contains("|akella-zoom2"), b(&sel,"customlock"));
                assert_eq!(js.contains("isValid(st.control)"), b(&sel,"customlock"));
                for p in SCOPE_FILES {f.remove(p);}
                let mut classic=sel.clone();
                classic.insert("vin".into(),"burden".into());
                classic.insert("vin.scope".into(),"cross".into());
                classic.insert("vin.zoom".into(),1.55.into());
                assert!(!eng.plan(&classic,&|_,_|{}).contains_key(&engine::SLOT_VIN));
            }
            if let Some(ref old)=origin {assert!(&f==old);} else {origin=Some(f);}
            println!("{id}: OK");
        }
        std::fs::write(format!("{data}/variants.json"),serde_json::to_vec(&report).unwrap()).unwrap();
    }
    #[test]
    fn akella_replaces_only_overlaps() {
        engine::init_paths();
        let mut s=json!({"vin":"burden","vin.skin":"makiatto","vin.fire":"izanagi","vin.scope":"cross"}).as_object().unwrap().clone();
        let mut e=json!({"enabled":true,"parts":{"skin":true,"fire":true,"aim":false,"ult":true,"ivory1":true}});
        let scope=s["vin.scope"].clone();
        s.insert("vin.ult".into(),true.into());
        choose_akella(&mut s,&e);
        assert_eq!(s["vin.skin"],"std"); assert_eq!(s["vin.fire"],"std");
        assert_eq!(s["vin.aim"],true); assert_eq!(s["vin.ult"],false);
        assert_eq!(s["vin.scope"],scope);
        s.insert("vin.fire".into(),"izanagi".into());
        assert!(choose_classic(&s,&mut e,"vin.fire"));
        assert_eq!(e["parts"]["fire"],false); assert_eq!(e["parts"]["skin"],true);
        s.insert("vin.skin".into(),"makiatto".into());
        assert!(choose_classic(&s,&mut e,"vin.skin"));
        assert_eq!(e["parts"]["skin"],false); assert_eq!(e["parts"]["ivory1"],true);
        assert!(mods::enabled(&e));
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires an isolated copy of the local profile and assets"]
fn akella_staged_packages() {
    use crate::{engine,mods,vpk};
    use std::fs;
    engine::init_paths();
    let data=engine::data();
    let target=format!("{data}/tested");
    assert!(std::path::Path::new(&data).join("akella.staging").is_file());
    fs::create_dir_all(&target).unwrap();
    let eng=engine::Engine::new();
    let entry=eng.items().iter().find(|e|mods::is_akella(e)).unwrap();
    let slot=mods::slot(entry);
    assert_eq!(slot,58);
    let mut sel=eng.state["applied"].as_object().unwrap().clone();
    sel.insert("vin".into(),"burden".into());
    sel.insert("vin.scope".into(),"cross".into());
    let plan=eng.plan(&sel,&|_,_|{});
    let mut ids=serde_json::json!({});
    let mut used=std::collections::HashSet::new();
    for sl in [2,11,slot] {
        let (key,build,_)=plan.get(&sl).unwrap();
        let path=format!("{target}/pak{sl:02}_dir.vpk");
        build(&path).unwrap();
        let files=vpk::read(&path).unwrap();
        if sl==slot { assert!(files.contains_key("models/heroes_staging/hornet_v3/hornet.vmdl_c")); }
        if sl==11 { assert!(files.keys().any(|k| k.contains("scope_fov"))); }
        if sl==slot {
            assert!(!files.keys().any(|p|p.starts_with("sounds/vo/")));
            let clashes:Vec<_>=files.keys().filter(|k|used.contains(*k)).collect();
            assert!(clashes.is_empty(),"{clashes:?}");
        }
        used.extend(files.keys().cloned());
        ids[sl.to_string()]=serde_json::json!({"key":key,"crc":engine::fcrc(&path).unwrap()});
        println!("slot {sl} {} files",files.len());
    }
    fs::write(format!("{target}/keys.json"),serde_json::to_vec_pretty(&ids).unwrap()).unwrap();
    fs::write(format!("{target}/signature.json"),serde_json::to_vec(&serde_json::json!([mods::Store::signature(eng.items()),eng.autofix()])).unwrap()).unwrap();
}
