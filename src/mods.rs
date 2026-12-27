//! Импорт чужих модов: тип (скин / звук / HUD / карта), герой, части с галочками, конфликты и автоисправление.
use crate::{catalog, vpk};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

pub const PARTS: &[(&str, &str)] = &[("skin", "Скин и модель"), ("sound", "Звук"), ("ui", "Интерфейс (HUD)"), ("map", "Карта"), ("other", "Прочее")];
const PREFIX: &[(&str, &[&str])] = &[
    ("skin", &["models/", "materials/", "textures/", "particles/", "characters/", "animgraph/"]),
    ("sound", &["sounds/", "soundevents/", "soundstacks/"]),
    ("ui", &["panorama/", "resource/"]),
    ("map", &["maps/"]),
];
/// имя в файлах -> русское имя героя
const EXTRA: &[(&str, &str)] = &[
    ("hornet", "Виндикта"), ("priest", "Венатор"), ("artist", "Виолет"), ("haze", "Хейз"), ("kelvin", "Келвин"), ("viscous", "Вискос"),
    ("vampirebat", "Мина"), ("ghost", "Леди Гейст"), ("tengu", "Ямато"), ("synth", "Пэйдж"), ("inferno", "Инфернус"), ("bookworm", "Парадокс"),
    ("gigawatt", "Седой"), ("werewolf", "Волк"), ("operative", "Шив"), ("forge", "Макгиннис"), ("atlas", "Аполлон"), ("drifter", "Дрифтер"), ("doorman", "Швейцар"),
];
pub const FIRST_SLOT: i64 = 30;

/// Достаёт из 7z только .vpk: имя файла берётся без пути из архива, наружу из dir записать нельзя.
fn un7z(src: &str, dir: &str) -> Result<Vec<String>, String> {
    let err = |e: sevenz_rust2::Error| format!("не распаковать 7z: {e}");
    let mut r = sevenz_rust2::ArchiveReader::open(src, sevenz_rust2::Password::empty()).map_err(err)?;
    let mut vpks: Vec<String> = vec![];
    r.for_each_entries(|e, data| {
        let name = e.name().rsplit(['/', '\\', ':']).next().unwrap_or_default();
        if !e.is_directory() && name.to_lowercase().ends_with(".vpk") {
            let d = format!("{dir}/{}", vpks.len());
            fs::create_dir_all(&d)?;
            let p = format!("{d}/{name}");
            std::io::copy(data, &mut fs::File::create(&p)?)?;
            vpks.push(p);
        } else {
            std::io::copy(data, &mut std::io::sink())?;
        }
        Ok(true)
    }).map_err(err)?;
    if vpks.is_empty() {
        return Err("в архиве нет .vpk".into());
    }
    vpks.sort();
    Ok(vpks)
}

/// Запасная распаковка rar: только .vpk, имя без пути из архива, контрольные суммы проверяет библиотека.
fn unrar_own(src: &str, dir: &str) -> Result<Vec<String>, String> {
    let data = fs::read(src).map_err(|e| e.to_string())?;
    let archive = rar_codec::Archive::open(&data).map_err(|e| e.to_string())?;
    let mut vpks: Vec<String> = vec![];
    for entry in archive.entries() {
        let name = entry.name.rsplit(['/', '\\', ':']).next().unwrap_or_default();
        if !name.to_lowercase().ends_with(".vpk") {
            continue;
        }
        // отдельная папка на файл: одинаковые имена и недописанное после tar не мешают
        let d = format!("{dir}/own{}", vpks.len());
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let p = format!("{d}/{name}");
        fs::write(&p, archive.extract(entry).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        vpks.push(p);
    }
    if vpks.is_empty() {
        return Err("в архиве нет .vpk".into());
    }
    vpks.sort();
    Ok(vpks)
}

/// Распаковывает rar в dir и возвращает пути всех .vpk внутри.
fn unrar(src: &str, dir: &str) -> Result<Vec<String>, String> {
    use std::os::windows::process::CommandExt;
    let tar = format!("{}/System32/tar.exe", std::env::var("SystemRoot").unwrap_or("C:/Windows".into()));
    let out = std::process::Command::new(tar).args(["-xf", src, "-C", dir]).creation_flags(0x0800_0000).output().map_err(|e| format!("не распаковать rar: {e}"))?;
    if !out.status.success() {
        // tar из Windows 10 портит часть больших RAR5 — тогда распаковываем сами
        return std::panic::catch_unwind(|| unrar_own(src, dir)).unwrap_or_else(|_| Err("файл повреждён".into()))
            .map_err(|e| format!("не распаковать rar: {e}"));
    }    let (mut dirs, mut vpks) = (vec![std::path::PathBuf::from(dir)], Vec::new());
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(d).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vpk")) {
                vpks.push(p.to_string_lossy().into_owned());
            }
        }
    }
    if vpks.is_empty() {
        return Err("в архиве нет .vpk".into());
    }
    vpks.sort();
    Ok(vpks)
}

/// Достаёт .vpk из скачанного файла в пустую папку dir, ничего не устанавливая (для 3D-просмотра).
pub fn unpack(src: &str, dir: &str) -> Result<Vec<String>, String> {
    let err = |e: std::io::Error| e.to_string();
    let mut f = fs::File::open(src).map_err(err)?;
    let mut magic = [0u8; 4];
    let _ = std::io::Read::read(&mut f, &mut magic);
    if magic == [b'7', b'z', 0xBC, 0xAF] {
        return un7z(src, dir);
    }
    if &magic == b"Rar!" {
        return unrar(src, dir);
    }
    let Ok(mut z) = zip::ZipArchive::new(f) else {
        return Ok(vec![src.to_string()]);
    };
    let names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).filter(|n| n.to_lowercase().ends_with(".vpk")).collect();
    let mut out = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let mut zf = z.by_name(n).map_err(|e| e.to_string())?;
        let p = format!("{dir}/{i}.vpk");
        std::io::copy(&mut zf, &mut fs::File::create(&p).map_err(err)?).map_err(err)?;
        out.push(p);
    }
    if out.is_empty() {
        return Err("в архиве нет .vpk".into());
    }
    Ok(out)
}

fn hero_name(k: &str) -> Option<&'static str> {
    EXTRA.iter().chain(catalog::HEROES.iter()).find(|h| h.0 == k).map(|h| h.1)
}

pub fn part_of(path: &str) -> &'static str {
    let p = path.to_lowercase();
    PREFIX.iter().find(|(_, pre)| pre.iter().any(|x| p.starts_with(x))).map(|x| x.0).unwrap_or("other")
}

/// -> (счётчики частей, герой)
pub fn analyze(paths: &[String]) -> (Map<String, Value>, Option<String>) {
    let mut cnt: Map<String, Value> = Map::new();
    let mut heroes: Vec<(String, i64)> = Vec::new();
    for p in paths {
        let k = part_of(p);
        let n = cnt.get(k).and_then(Value::as_i64).unwrap_or(0) + 1;
        cnt.insert(k.into(), n.into());
        if k == "skin" || k == "sound" {
            let low = p.to_lowercase();
            let toks: BTreeSet<&str> = low.split(['/', '_', '.', '-']).collect();
            for t in toks {
                if hero_name(t).is_some() {
                    match heroes.iter_mut().find(|h| h.0 == t) {
                        Some(h) => h.1 += 1,
                        None => heroes.push((t.to_string(), 1)),
                    }
                }
            }
        }
    }
    // как max() в Python: при равенстве побеждает первый встреченный
    let mut top: Option<(String, i64)> = None;
    for h in heroes {
        if top.as_ref().is_none_or(|t| h.1 > t.1) {
            top = Some(h);
        }
    }
    (cnt, top.map(|t| t.0))
}

pub fn kind_label(cnt: &Map<String, Value>, hero: Option<&str>) -> String {
    let name = [("skin", "скин"), ("sound", "звук"), ("ui", "HUD"), ("map", "карта")];
    let on: Vec<&str> = name.iter().filter(|(k, _)| cnt.get(*k).and_then(Value::as_i64).unwrap_or(0) > 0).map(|x| x.1).collect();
    if on.is_empty() {
        return "прочее".into();
    }
    let s = on.join(" + ");
    let mut c = s.chars();
    let mut out: String = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    if let Some(h) = hero.and_then(hero_name) {
        out += &format!(" · {h}");
    }
    out
}

pub fn s<'a>(e: &'a Value, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}
pub fn slot(e: &Value) -> i64 {
    e.get("slot").and_then(Value::as_i64).unwrap_or(0)
}
pub fn enabled(e: &Value) -> bool {
    e.get("enabled").and_then(Value::as_bool).unwrap_or(false)
}
fn part_on(e: &Value, part: &str) -> bool {
    e.get("parts").and_then(|p| p.get(part)).and_then(Value::as_bool).unwrap_or(true)
}

pub fn is_akella(e: &Value) -> bool {
    s(e, "edition") == "emvasu.akella" && s(e, "hero") == "hornet"
}

/// Часть мода, к которой относится файл.
pub fn part_key<'a>(e: &'a Value, path: &str) -> &'a str {
    if is_akella(e) {
        if crate::akella::SCOPE_FILES.contains(&path) {
            if let Some(id)=crate::akella::scope(e) {return id;}
        }
        // Keep the base costume, rifle and their animation files together.
        return e["routes"].get(path).and_then(Value::as_str).unwrap_or("skin");
    }
    part_of(path)
}

fn keep_path(e: &Value, path: &str) -> bool {
    // Older AKella packages also bundled speech. Always keep the game's voice.
    !(is_akella(e) && path.starts_with("sounds/vo/")) && part_on(e, part_key(e, path))
}

/// Меняет ли files то же самое: общая модель героя или хотя бы половина файлов mine.
pub fn same_thing<'a>(mine: impl Iterator<Item = &'a String>, files: &BTreeSet<String>) -> bool {
    let (mut all, mut both) = (0, 0);
    for p in mine {
        all += 1;
        if files.contains(p) {
            if p.starts_with("models/heroes") && p.ends_with(".vmdl_c") {
                return true;
            }
            both += 1;
        }
    }
    both > 0 && both * 2 >= all
}

#[cfg(test)]
#[test]
fn akella_legacy_voice_is_excluded() {
    let line = "sounds/vo/hornet/test.vsnd_c";
    let mut e = serde_json::json!({"hero":"hornet", "edition":"emvasu.akella",
        "parts":{"voice":true,"skin":true}, "routes":{(line):"voice"}});
    assert!(!keep_path(&e, line));
    e["routes"] = serde_json::json!({});
    assert!(!keep_path(&e, line));
    assert!(keep_path(&e, "sounds/abilities/hornet/fire.vsnd_c"));
}

#[test]
fn akella_refresh_preserves_choices_and_custom_files() {
    let dir = std::env::temp_dir().join(format!("akella-{:016x}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let store = Store::new(dir.to_str().unwrap());
    let src = dir.join("lib.vpk").to_str().unwrap().to_owned();
    let icon = "panorama/images/heroes/hornet_mm_psd.vtex_c";
    vpk::write(&src, &vpk::Files::from([(icon.into(), vec![1, 2])])).unwrap();
    let mut e = json!({"id":"abcd1234","file":"abcd1234.vpk","hero":"hornet","edition":"emvasu.akella",
        "stamp":crc32fast::hash(b"old"),"parts":{"scope_D":true,"flight":false,"skin":true},"slot":58});
    let parts = e["parts"].clone();
    let meta = json!({"stamp":crate::engine::fcrc(&src).unwrap(),"counts":{"skin":1},"routes":{}});
    let refresh = |entry: &mut Value| store.refresh_akella(entry, &src, meta.as_object().unwrap()).unwrap();
    let dst = store.path(&e);
    fs::write(&dst, b"custom").unwrap();
    refresh(&mut e);
    assert_eq!(fs::read(&dst).unwrap(), b"custom");
    fs::write(&dst, b"old").unwrap();
    assert!(store.paths(&e).is_empty());
    refresh(&mut e);
    assert_eq!(store.paths(&e).as_slice(), &[icon]);
    assert_eq!(e["stamp"], meta["stamp"]);
    assert_eq!(e["counts"], meta["counts"]);
    assert_eq!(e["parts"], parts);
    assert_eq!(e["slot"], 58);
    assert_eq!(fs::read(&dst).unwrap(), fs::read(&src).unwrap());
    fs::remove_dir_all(dir).unwrap();
}

/// Свои моды: файлы в DATA/mods, записи в state["custom"].
pub struct Store {
    pub dir: String,
    cache: Mutex<HashMap<String, std::sync::Arc<Vec<String>>>>,
}

impl Store {
    pub fn new(data: &str) -> Store {
        let dir = format!("{data}/mods");
        let _ = fs::create_dir_all(&dir);
        Store { dir, cache: Mutex::new(HashMap::new()) }
    }

    pub fn path(&self, e: &Value) -> String {
        format!("{}/{}", self.dir, s(e, "file"))
    }

    pub fn paths(&self, e: &Value) -> std::sync::Arc<Vec<String>> {
        let id = s(e, "id").to_string();
        if let Some(p) = self.cache.lock().unwrap().get(&id) {
            return p.clone();
        }
        let v: Vec<String> = fs::read_to_string(self.path(e) + ".idx").ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let a = std::sync::Arc::new(v);
        self.cache.lock().unwrap().insert(id, a.clone());
        a
    }

    /// Обновляем встроенный пакет и индекс, сохраняя слот, прицел и выбор частей.
    pub fn refresh_akella(&self, e: &mut Value, src: &str, meta: &Map<String, Value>) -> Result<(), String> {
        let (Some(old), Some(new)) = (e["stamp"].as_u64(), meta.get("stamp").and_then(Value::as_u64)) else { return Ok(()) };
        if old == new || !is_akella(e) { return Ok(()); }
        let id = s(e, "id");
        if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_hexdigit()) || s(e, "file") != format!("{id}.vpk") {
            return Err("неизвестное имя файла".into());
        }
        let dst = self.path(e);
        let current = u64::from(crate::engine::fcrc(&dst)?);
        // При прерванном обновлении VPK может быть уже новым, а индекс ещё старым.
        if current != old && current != new { return Ok(()); } // пользовательская правка
        let bytes = fs::read(src).map_err(|err| err.to_string())?;
        if u64::from(crc32fast::hash(&bytes)) != new { return Err("неверная сумма встроенного мода".into()); }
        let names = vpk::names(src)?;
        let index = serde_json::to_vec(&names).map_err(|err| err.to_string())?;
        let replace = |path: &str, data: &[u8]| -> Result<(), String> {
            let tmp = format!("{path}.new");
            fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, path)).map_err(|err| err.to_string())
        };
        if current == old { replace(&dst, &bytes)?; }
        replace(&format!("{dst}.idx"), &index)?;
        self.cache.lock().unwrap().remove(id);
        for k in ["counts", "routes", "stamp"] {
            e[k] = meta[k].clone();
        }
        Ok(())
    }

    pub fn next_slot(items: &[Value], addons: &str, owned: &Map<String, Value>) -> i64 {
        let used: BTreeSet<i64> = items.iter().map(slot).collect();
        let mut sl = FIRST_SLOT;
        while used.contains(&sl) || (Path::new(&format!("{addons}/pak{sl:02}_dir.vpk")).is_file() && !owned.contains_key(&sl.to_string())) {
            sl += 1;
        }
        sl
    }

    pub fn add_vpk(&self, items: &mut Vec<Value>, src: &str, name: &str, addons: &str, owned: &Map<String, Value>, enabled: bool, note: &str) -> Result<Value, String> {
        let paths = vpk::names(src)?;
        if paths.is_empty() {
            return Err("в моде нет файлов".into());
        }
        let uid: String = format!("{:08x}", rand::random::<u32>());
        fs::copy(src, format!("{}/{uid}.vpk", self.dir)).map_err(|e| e.to_string())?;
        fs::write(format!("{}/{uid}.vpk.idx", self.dir), serde_json::to_string(&paths).unwrap()).map_err(|e| e.to_string())?;
        let (cnt, hero) = analyze(&paths);
        let parts: Map<String, Value> = cnt.keys().map(|k| (k.clone(), Value::Bool(true))).collect();
        let e = json!({"id": uid, "name": name, "file": format!("{uid}.vpk"), "slot": Self::next_slot(items, addons, owned), "enabled": enabled,
                       "counts": cnt, "hero": hero, "kind": kind_label(&cnt, hero.as_deref()), "parts": parts, "note": note});
        items.push(e.clone());
        Ok(e)
    }

    /// vpk или zip с vpk внутри -> новые записи.
    pub fn add_file(&self, items: &mut Vec<Value>, src: &str, addons: &str, owned: &Map<String, Value>) -> Result<Vec<Value>, String> {
        let stem = Path::new(src).file_stem().and_then(|x| x.to_str()).unwrap_or("мод");
        let strip = |n: &str| n.strip_suffix("_dir").unwrap_or(n).to_string();
        let mut f = fs::File::open(src).map_err(|e| e.to_string())?;
        let mut magic = [0u8; 4];
        let _ = std::io::Read::read(&mut f, &mut magic);
        let seven = magic == [b'7', b'z', 0xBC, 0xAF];
        if &magic == b"Rar!" || seven {
            // rar распаковывает встроенный в Windows tar (libarchive, «..» в путях не пропускает); 7z он не умеет
            let tmp = format!("{}/_rar", self.dir);
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
            let res = if seven { un7z(src, &tmp) } else { unrar(src, &tmp) }.and_then(|vpks| {
                let one = vpks.len() == 1;
                vpks.iter().map(|p| {
                    let base = Path::new(p).file_stem().and_then(|x| x.to_str()).unwrap_or("мод");
                    let name = if one { stem.to_string() } else { strip(base) };
                    self.add_vpk(items, p, &name, addons, owned, false, "")
                }).collect()
            });
            let _ = fs::remove_dir_all(&tmp);
            return res;
        }
        let Ok(mut z) = zip::ZipArchive::new(f) else {
            return Ok(vec![self.add_vpk(items, src, &strip(stem), addons, owned, false, "")?]);
        };
        let vpks: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).filter(|n| n.to_lowercase().ends_with(".vpk")).collect();
        let tmp = format!("{}/_tmp", self.dir);
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        let res = (|| -> Result<(), String> {
            for (i, n) in vpks.iter().enumerate() {
                let mut zf = z.by_name(n).map_err(|e| e.to_string())?;
                if zf.is_dir() {
                    continue;
                }
                let p = format!("{tmp}/{i}.vpk");
                let mut w = fs::File::create(&p).map_err(|e| e.to_string())?;
                std::io::copy(&mut zf, &mut w).map_err(|e| e.to_string())?;
                drop(w);
                let base = Path::new(n).file_stem().and_then(|x| x.to_str()).unwrap_or("мод");
                let name = if vpks.len() == 1 { stem.to_string() } else { strip(base) };
                out.push(self.add_vpk(items, &p, &name, addons, owned, false, "")?);
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&tmp);
        res?;
        if out.is_empty() {
            return Err("в архиве нет .vpk".into());
        }
        Ok(out)
    }

    /// Мод из списка, который меняет почти те же файлы (от 80%): второй такой ставить незачем.
    pub fn twin<'a>(&self, items: &'a [Value], e: &Value) -> Option<&'a Value> {
        let mine = self.paths(e);
        let a: BTreeSet<&String> = mine.iter().collect();
        items.iter().filter(|x| s(x, "id") != s(e, "id")).find(|x| {
            let b = self.paths(x);
            // почти одинаковые списки, или крупный мод целиком входит в другой («Settings Plus» и «... Cuts»);
            // мелкий мод внутри большого — не копия, о нём скажет проверка конфликтов
            let (both, small, big) = (b.iter().filter(|p| a.contains(p)).count(), a.len().min(b.len()), a.len().max(b.len()));
            small > 0 && (both * 5 >= big * 4 || small >= 20 && both * 5 >= small * 4)
        })
    }

    pub fn remove(&self, items: &mut Vec<Value>, id: &str) {
        if let Some(i) = items.iter().position(|e| s(e, "id") == id) {
            let e = items.remove(i);
            let _ = fs::remove_file(self.path(&e));
            let _ = fs::remove_file(self.path(&e) + ".idx");
            self.cache.lock().unwrap().remove(id);
        }
    }

    /// Пути, которые мод хотел бы положить: только включённые части.
    pub fn kept(&self, e: &Value) -> BTreeSet<String> {
        let mut paths:BTreeSet<_>=self.paths(e).iter().filter(|p| keep_path(e, p)).cloned().collect();
        if let Some(id)=crate::akella::scope(e) {
            paths.extend(crate::akella::files(id).iter().map(|s|s.to_string()));
        }
        paths
    }

    pub fn order(items: &[Value]) -> Vec<&Value> {
        let mut v: Vec<&Value> = items.iter().filter(|e| enabled(e)).collect();
        v.sort_by_key(|e| slot(e));
        v
    }

    /// Выключает у включённых модов героя части, которые меняют то же, что files; мод без скина и звука выключается целиком. -> их названия
    pub fn yield_to(&self, items: &mut [Value], hero: &str, files: &BTreeSet<String>, skip: &dyn Fn(&Value) -> bool) -> Vec<String> {
        let mut out = vec![];
        for o in items.iter_mut().filter(|o| enabled(o) && s(o, "hero") == hero) {
            if skip(o) {
                continue;
            }
            let mut parts: HashMap<String, Vec<String>> = HashMap::new();
            for p in self.kept(o) {
                parts.entry(part_key(o, &p).to_string()).or_default().push(p);
            }
            parts.retain(|k, _| !matches!(k.as_str(), "ui" | "map" | "other"));
            let off: Vec<&String> = parts.iter().filter(|(_, v)| same_thing(v.iter(), files)).map(|x| x.0).collect();
            if off.is_empty() {
                continue;
            }
            if off.len() == parts.len() {
                o["enabled"] = false.into();
            } else {
                for k in off {
                    o["parts"][k] = false.into();
                }
            }
            out.push(s(o, "name").to_string());
        }
        out
    }

    /// Пути, которые автофикс уберёт: их уже забрал мод с меньшим номером pak.
    pub fn dropped(&self, items: &[Value], e: &Value, autofix: bool) -> BTreeSet<String> {
        if !autofix {
            return BTreeSet::new();
        }
        let mine = self.kept(e);
        let mut taken = BTreeSet::new();
        for o in Self::order(items) {
            if slot(o) < slot(e) {
                let k = self.kept(o);
                taken.extend(mine.intersection(&k).cloned());
            }
        }
        // The layout, style, script and reticle cannot be installed independently.
        if let Some(id)=crate::akella::scope(e) {
            let scope=crate::akella::files(id);
            if scope.iter().any(|p|taken.contains(*p)) {taken.extend(scope.iter().map(|p|p.to_string()));}
        }
        taken
    }

    /// {с чем: (сколько общих файлов, другой сильнее)}: свои моды и любые pakNN в addons.
    pub fn conflicts(&self, items: &[Value], e: &Value, addons: &str) -> Vec<(String, usize, bool)> {
        let mine = self.kept(e);
        let mut out = Vec::new();
        for o in items {
            if s(o, "id") != s(e, "id") && enabled(o) {
                let n = mine.intersection(&self.kept(o)).count();
                if n > 0 {
                    out.push((s(o, "name").to_string(), n, slot(o) < slot(e)));
                }
            }
        }
        let own: BTreeSet<i64> = items.iter().map(slot).collect();
        let re = regex::Regex::new(r"^pak(\d+)_dir\.vpk$").unwrap();
        let Ok(rd) = fs::read_dir(addons) else { return out };
        let mut files: Vec<String> = rd.flatten().filter_map(|d| d.file_name().into_string().ok()).filter(|f| f.ends_with(".vpk")).collect();
        files.sort();
        for f in files {
            let full = format!("{addons}/{f}");
            if let Some(c) = re.captures(&f) {
                let num: i64 = c[1].parse().unwrap_or(0);
                if num >= 5 && !own.contains(&num) {
                    let Ok(names) = vpk::names(&full) else { continue };
                    let n = names.iter().filter(|p| mine.contains(*p)).count();
                    if n > 0 {
                        out.push((format!("pak{}", &c[1]), n, num < slot(e)));
                    }
                }
            } else if f.ends_with("_dir.vpk") {
                let Ok(names) = vpk::names(&full) else { continue };
                let n = names.iter().filter(|p| mine.contains(*p)).count();
                if n > 0 {
                    out.push((f[..f.len() - 8].to_string(), n, false));
                }
            }
        }
        out
    }

    pub fn effective(&self, items: &[Value], e: &Value, autofix: bool) -> bool {
        let d = self.dropped(items, e, autofix);
        self.kept(e).iter().any(|p| !d.contains(p))
    }

    pub fn build(&self, items: &[Value], e: &Value, dst: &str, autofix: bool) -> Result<(), String> {
        let mut files = vpk::read(&self.path(e))?;
        let drop = self.dropped(items, e, autofix);
        if let Some(id)=crate::akella::scope(e) {
            let scope=crate::akella::files(id);
            if !drop.contains(scope[0]) {
                let overlay=vpk::read(&format!("{}/vin_akella/{id}.vpk",crate::engine::lib()))?;
                if overlay.len()!=scope.len() || !scope.iter().all(|p|overlay.contains_key(*p)) {
                    return Err(format!("AKella: неполный прицел {id}"));
                }
                files.extend(overlay);
            }
        }
        let keep: vpk::Files = files.into_iter().filter(|(p, _)| keep_path(e, p) && !drop.contains(p)).collect();
        if keep.is_empty() {
            return Err(format!("в «{}» после фильтра не осталось файлов", s(e, "name")));
        }
        vpk::write(dst, &keep)
    }

    pub fn key(&self, items: &[Value], e: &Value, autofix: bool) -> String {
        let d: Vec<String> = self.dropped(items, e, autofix).into_iter().collect();
        let mut parts: Vec<(&String, bool)> = e.get("parts").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k, v.as_bool().unwrap_or(true))).collect()).unwrap_or_default();
        parts.sort();
        let on: Vec<&str> = parts.iter().filter(|x| x.1).map(|x| x.0.as_str()).collect();
        format!("cus|{}|{}|{}|{}", s(e, "id"), on.join(","), crc32fast::hash(d.join("\n").as_bytes()), e["stamp"])
    }

    pub fn signature(items: &[Value]) -> Value {
        Value::Array(items.iter().map(|e| {
            let mut parts: Vec<(String, Value)> = e.get("parts").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
            parts.sort_by(|a, b| a.0.cmp(&b.0));
            json!([e.get("id"), e.get("slot"), e.get("enabled"), e.get("stamp"), parts.into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()])
        }).collect())
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn same_thing_turns_off_elsewhere() {
        let d = std::env::temp_dir().join(format!("vasu_yield_{}", rand::random::<u32>()));
        let d = d.to_str().unwrap().replace('\\', "/");
        fs::create_dir_all(&d).unwrap();
        let st = Store::new(&d);
        let mut items = vec![];
        let (model, fire) = ("models/heroes_staging/haze/haze.vmdl_c", "sounds/weapons/haze/fire.vsnd_c");
        for (n, files) in [("new", vec![model]), ("both", vec![model, fire]), ("skin", vec![model, "models/heroes_staging/haze/a.vmat_c", "addoninfo.txt"]),
            ("fx", vec!["particles/abilities/haze/a.vpcf_c"]), ("page", vec![model]), ("other", vec!["models/heroes_staging/kelvin/kelvin.vmdl_c"])] {
            let f: vpk::Files = files.into_iter().map(|k| (k.to_string(), b"1".to_vec())).collect();
            vpk::write(&format!("{d}/{n}.vpk"), &f).unwrap();
            st.add_vpk(&mut items, &format!("{d}/{n}.vpk"), n, &d, &Map::new(), true, "").unwrap();
        }
        let files = st.kept(&items[0]);
        let mut off = st.yield_to(&mut items, "haze", &files, &|o| matches!(s(o, "name"), "new" | "page"));
        off.sort();
        assert_eq!(off, ["both", "skin"]);
        assert_eq!(items.iter().map(enabled).collect::<Vec<_>>(), [true, true, false, true, true, true]);
        assert_eq!(items[1]["parts"], json!({"skin": false, "sound": true}));
        // выключенный целиком хранит части: повторное включение вернёт всё
        assert_eq!(items[2]["parts"]["skin"], true);
        let _ = fs::remove_dir_all(&d);
    }
    /// cargo test -- --ignored, путь к настоящему архиву в VASU_TEST_RAR
    #[test]
    #[ignore]
    fn rar() {
        let src = std::env::var("VASU_TEST_RAR").unwrap();
        let d = std::env::temp_dir().join(format!("vasu_rar_{}", rand::random::<u32>()));
        fs::create_dir_all(&d).unwrap();
        let v = unrar(&src, d.to_str().unwrap()).unwrap();
        assert!(!v.is_empty() && fs::metadata(&v[0]).unwrap().len() > 0);
        let _ = fs::remove_dir_all(d);
    }
    /// то же для 7z: путь в VASU_TEST_7Z
    #[test]
    #[ignore]
    fn sevenz() {
        let src = std::env::var("VASU_TEST_7Z").unwrap();
        let d = std::env::temp_dir().join(format!("vasu_7z_{}", rand::random::<u32>()));
        fs::create_dir_all(&d).unwrap();
        let v = un7z(&src, d.to_str().unwrap()).unwrap();
        assert!(fs::metadata(&v[0]).unwrap().len() > 0);
        let _ = fs::remove_dir_all(d);
    }
    #[test]
    fn store() {
        let (cnt, h) = analyze(&["models/heroes_wip/hornet/a.vmdl_c".into(), "sounds/vo/hornet/x.vsnd_c".into(), "panorama/layout/a.vxml_c".into()]);
        assert_eq!((cnt.len(), h.as_deref()), (3, Some("hornet")));
        let mut c = Map::new();
        c.insert("sound".into(), 3.into());
        assert_eq!(kind_label(&c, Some("haze")), "Звук · Хейз");
        let d = std::env::temp_dir().join(format!("vasu_mods_{}", rand::random::<u32>()));
        let d = d.to_str().unwrap().replace('\\', "/");
        fs::create_dir_all(&d).unwrap();
        for (n, files) in [("a", vec![("sounds/x.vsnd_c", b"1"), ("models/m.vmdl_c", b"2")]), ("b", vec![("sounds/x.vsnd_c", b"3"), ("panorama/p.vxml_c", b"4")])] {
            let f: vpk::Files = files.into_iter().map(|(k, v)| (k.to_string(), v.to_vec())).collect();
            vpk::write(&format!("{d}/{n}.vpk"), &f).unwrap();
        }
        let st = Store::new(&d);
        let mut items = Vec::new();
        let owned = Map::new();
        st.add_file(&mut items, &format!("{d}/a.vpk"), &d, &owned).unwrap();
        st.add_file(&mut items, &format!("{d}/b.vpk"), &d, &owned).unwrap();
        for e in items.iter_mut() {
            e["enabled"] = true.into();
        }
        assert_eq!((slot(&items[0]), slot(&items[1])), (30, 31));
        let name = |e: Option<&Value>| e.map(|e| s(e, "id").to_string());
        let copy = st.add_file(&mut items, &format!("{d}/a.vpk"), &d, &owned).unwrap().remove(0);
        assert_eq!(name(st.twin(&items, &copy)), name(items.first()));
        st.remove(&mut items, s(&copy, "id"));
        let (a, b) = (items[0].clone(), items[1].clone());
        assert_eq!(st.dropped(&items, &b, true).into_iter().collect::<Vec<_>>(), vec!["sounds/x.vsnd_c"]);
        assert!(st.dropped(&items, &a, true).is_empty());
        assert_eq!(st.conflicts(&items, &b, &d)[0].1, 1);
        st.build(&items, &b, &format!("{d}/o.vpk"), true).unwrap();
        assert_eq!(vpk::read(&format!("{d}/o.vpk")).unwrap().keys().cloned().collect::<Vec<_>>(), vec!["panorama/p.vxml_c"]);
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod rar_test {
    /// Большой rar, который tar не берёт: VASU_TEST_RAR=файл VASU_TEST_OUT=папка cargo test -- --ignored big_rar
    #[test]
    #[ignore]
    fn big_rar() {
        let dir = format!("{}/rar_test", std::env::var("VASU_TEST_OUT").unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        let vpks = super::unrar(&std::env::var("VASU_TEST_RAR").unwrap(), &dir).unwrap();
        println!("{vpks:?}");
        for v in vpks {
            println!("{v}: {} файлов, суммы сошлись", crate::vpk::read(&v).unwrap().len());
        }
    }
}
