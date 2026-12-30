//! Макеты интерфейса, отставшие от игры. Мод подменяет макет своей старой копией; если игра после
//! обновления ищет в нём новую панель, она падает при запуске. Недостающее дописываем в макет мода из
//! макета самой игры. Макет в блоке LaCo — это дерево KV3 (двоичный формат Valve).
use crate::{vpk, vres};
use std::collections::{HashMap, HashSet};

/// В макетах бывают только эти значения; на остальных чтение отказывается.
#[derive(Clone, PartialEq, Debug)]
enum Kv {
    Obj(Vec<(String, Kv)>),
    Arr(Vec<Kv>),
    Str(String),
    Int(i32),
}

const V5: [u8; 4] = [5, 0x33, 0x56, 0x4B];
const V0: [u8; 4] = [0x56, 0x4B, 0x56, 3];
/// Кодировка «без сжатия» в старом формате.
const V0_PLAIN: [u8; 16] = [0, 5, 0x86, 0x1B, 0xD8, 0xF7, 0xC1, 0x40, 0xAD, 0x82, 0x75, 0xA4, 0x82, 0x67, 0xE7, 0x14];
const END: [u8; 4] = [0, 0xDD, 0xEE, 0xFF];

// дорожки чтения; в старом формате всё лежит в одной
const TYPES: usize = 0;
const INTS: usize = 1;
const LENS: usize = 2;
const BYTES: usize = 3;
const AUX: usize = 4;

struct Rd<'a> {
    lane: [&'a [u8]; 5],
    one: bool,
    strs: Vec<String>,
}

impl<'a> Rd<'a> {
    fn take(&mut self, i: usize, n: usize) -> Option<&'a [u8]> {
        let l = &mut self.lane[if self.one { 0 } else { i }];
        let (a, b) = (l.get(..n)?, l.get(n..)?);
        *l = b;
        Some(a)
    }
    fn byte(&mut self, i: usize) -> Option<u8> {
        Some(self.take(i, 1)?[0])
    }
    fn int(&mut self, i: usize) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(i, 4)?.try_into().ok()?))
    }
    fn len(&mut self, i: usize) -> Option<usize> {
        usize::try_from(self.int(i)?).ok().filter(|n| *n < 1 << 20)
    }
    fn string(&mut self) -> Option<String> {
        let i = self.int(INTS)?;
        if i < 0 { Some(String::new()) } else { self.strs.get(i as usize).cloned() }
    }
    /// Тип с флагами (старшие биты) в макетах не встречается.
    fn kind(&mut self) -> Option<u8> {
        self.byte(TYPES).filter(|t| t & 0xC0 == 0)
    }

    fn value(&mut self, t: u8, from: usize, depth: u8) -> Option<Kv> {
        let depth = depth.checked_sub(1)?;
        Some(match t {
            6 => Kv::Str(self.string()?),
            8 => {
                let n = self.len(INTS)?;
                let mut a = Vec::new();
                for _ in 0..n {
                    let t = self.kind()?;
                    a.push(self.value(t, INTS, depth)?);
                }
                Kv::Arr(a)
            }
            9 => {
                // в новом формате длины объектов лежат отдельно
                let n = self.len(LENS)?;
                let mut o = Vec::new();
                for _ in 0..n {
                    // имя в старом формате стоит перед типом, в новом они в разных дорожках
                    let (name, t) = if self.one {
                        let name = self.string()?;
                        (name, self.kind()?)
                    } else {
                        let t = self.kind()?;
                        (self.string()?, t)
                    };
                    o.push((name, self.value(t, INTS, depth)?));
                }
                Kv::Obj(o)
            }
            // типизированные массивы: 10 — длина int, 24 и 25 — длина байтом, у 25 числа в отдельном буфере
            10 | 24 | 25 => {
                let n = if t == 10 { self.len(INTS)? } else { self.byte(BYTES)? as usize };
                let sub = self.kind()?;
                let from = if t == 25 { AUX } else { INTS };
                let mut a = Vec::new();
                for _ in 0..n {
                    a.push(self.value(sub, from, depth)?);
                }
                Kv::Arr(a)
            }
            11 | 12 => Kv::Int(self.int(from)?),
            // int64 есть только в старом формате (номера строк), пишем обычным числом
            3 if self.one => Kv::Int(i64::from_le_bytes(self.take(from, 8)?.try_into().ok()?).try_into().ok()?),
            15 => Kv::Int(0),
            16 => Kv::Int(1),
            _ => return None,
        })
    }
}

fn u32_at(b: &[u8], p: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?) as usize)
}

fn cstrings(mut b: &[u8], n: usize) -> Option<(Vec<String>, &[u8])> {
    let mut out = Vec::new();
    for _ in 0..n {
        let end = b.iter().position(|&c| c == 0)?;
        out.push(String::from_utf8(b[..end].to_vec()).ok()?);
        b = &b[end + 1..];
    }
    Some((out, b))
}

fn align(p: usize, a: usize) -> usize {
    p.div_ceil(a) * a
}

/// (GUID формата, дерево)
fn parse(k: &[u8]) -> Option<([u8; 16], Kv)> {
    if k.get(..4)? == V0 {
        if k.get(4..20)? != V0_PLAIN {
            return None;
        }
        let (strs, rest) = cstrings(k.get(40..)?, u32_at(k, 36)?)?;
        let mut r = Rd { lane: [rest, &[], &[], &[], &[]], one: true, strs };
        let t = r.kind()?;
        let root = r.value(t, INTS, 64)?;
        return Some((k.get(20..36)?.try_into().ok()?, root));
    }
    if k.get(..4)? != V5 || u32_at(k, 56)? != 0 {
        return None;
    }
    let h = |p: usize| u32_at(k, p);
    let (u1, s1, u2, s2) = (h(72)?, h(76)?, h(80)?, h(84)?);
    let packed = h(20)?;
    let unpack = |from: usize, short: usize, size: usize| -> Option<Vec<u8>> {
        let out = match packed {
            0 => k.get(from..from + size)?.to_vec(),
            1 => crate::ru::lz4(k.get(from..from + short)?),
            _ => return None,
        };
        (out.len() == size).then_some(out)
    };
    let a = unpack(120, s1, u1)?;
    let b = unpack(120 + if packed == 1 { s1 } else { u1 }, s2, u2)?;

    let (c1, c4) = (h(28)?, h(32)?);
    let mut off = c1;
    if h(64)? > 0 {
        off = align(off, 2) + h(64)? * 2;
    }
    off = align(off, 4);
    let aux = a.get(off..off + c4 * 4)?;
    let (strs, _) = cstrings(a.get(..c1)?, u32_at(aux, 0)?)?;

    let (b1, b2, b4, b8, objects) = (h(88)?, h(92)?, h(96)?, h(100)?, h(108)?);
    let lens = b.get(..objects * 4)?;
    let mut off = objects * 4;
    let bytes = b.get(off..off + b1)?;
    off += b1;
    if b2 > 0 {
        off = align(off, 2) + b2 * 2;
    }
    off = align(off, 4);
    let ints = b.get(off..off + b4 * 4)?;
    off += b4 * 4;
    if b8 > 0 {
        off = align(off, 8) + b8 * 8;
    }
    let types = b.get(off..off + h(40)?)?;

    let mut r = Rd { lane: [types, ints, lens, bytes, aux.get(4..)?], one: false, strs };
    let t = r.kind()?;
    let root = r.value(t, INTS, 64)?;
    Some((k.get(4..20)?.try_into().ok()?, root))
}

#[derive(Default)]
struct Wr {
    types: Vec<u8>,
    ints: Vec<u8>,
    lens: Vec<u8>,
    strs: Vec<u8>,
    ids: HashMap<String, i32>,
    objects: u32,
    arrays: u32,
}

impl Wr {
    fn string(&mut self, s: &str) {
        let id = if s.is_empty() {
            -1
        } else if let Some(&i) = self.ids.get(s) {
            i
        } else {
            let i = self.ids.len() as i32;
            self.ids.insert(s.to_string(), i);
            self.strs.extend_from_slice(s.as_bytes());
            self.strs.push(0);
            i
        };
        self.ints.extend_from_slice(&id.to_le_bytes());
    }
    fn kind(&mut self, v: &Kv) {
        self.types.push(match v {
            Kv::Str(_) => 6,
            Kv::Arr(_) => 8,
            Kv::Obj(_) => 9,
            Kv::Int(_) => 11,
        });
    }
    fn value(&mut self, v: &Kv) {
        match v {
            Kv::Str(s) => self.string(s),
            Kv::Int(n) => self.ints.extend_from_slice(&n.to_le_bytes()),
            Kv::Arr(a) => {
                self.arrays += 1;
                self.ints.extend_from_slice(&(a.len() as i32).to_le_bytes());
                for x in a {
                    self.kind(x);
                    self.value(x);
                }
            }
            Kv::Obj(o) => {
                self.objects += 1;
                self.lens.extend_from_slice(&(o.len() as i32).to_le_bytes());
                for (name, x) in o {
                    self.kind(x);
                    self.string(name);
                    self.value(x);
                }
            }
        }
    }
}

/// Без сжатия, версия 5 — так же лежат макеты в самих модах.
fn write(format: &[u8; 16], root: &Kv) -> Vec<u8> {
    let mut w = Wr::default();
    w.kind(root);
    w.value(root);
    let mut a = w.strs.clone();
    let c1 = a.len();
    a.resize(align(c1, 4), 0);
    a.extend_from_slice(&(w.ids.len() as u32).to_le_bytes());
    let mut b = w.lens.clone();
    b.extend_from_slice(&w.ints);
    b.extend_from_slice(&w.types);
    b.extend_from_slice(&END);

    let (total, nodes, ints) = ((a.len() + b.len()) as u32, w.types.len() as u32, (w.ints.len() / 4) as u32);
    let mut out = V5.to_vec();
    out.extend_from_slice(format);
    // сжатие и словарь; счётчики первого буфера
    for n in [0, 0, c1 as u32, 1, 0, nodes] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(&(w.objects as u16).to_le_bytes());
    out.extend_from_slice(&(w.arrays as u16).to_le_bytes());
    for n in [total, total, 0, 0, 0, 0, a.len() as u32, 0, b.len() as u32, 0, 0, 0, ints, 0, nodes, w.objects, w.arrays, 0] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend(a);
    out.extend(b);
    out
}

fn get<'a>(n: &'a Kv, key: &str) -> Option<&'a Kv> {
    match n {
        Kv::Obj(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}
fn get_mut<'a>(n: &'a mut Kv, key: &str) -> Option<&'a mut Kv> {
    match n {
        Kv::Obj(o) => o.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}
fn text<'a>(n: &'a Kv, key: &str) -> &'a str {
    match get(n, key) {
        Some(Kv::Str(s)) => s,
        _ => "",
    }
}
fn kids(n: &Kv) -> Vec<&Kv> {
    match (get(n, "vecChildren"), get(n, "child")) {
        (Some(Kv::Arr(a)), _) => a.iter().collect(),
        (_, Some(c)) => vec![c],
        _ => vec![],
    }
}
fn kids_mut(n: &mut Kv) -> Vec<&mut Kv> {
    let key = if get(n, "vecChildren").is_some() { "vecChildren" } else { "child" };
    match get_mut(n, key) {
        Some(Kv::Arr(a)) => a.iter_mut().collect(),
        Some(c) => vec![c],
        None => vec![],
    }
}

/// Чем узел опознаётся: панель по id (внутри своего сниппета), сниппет по имени, подключение по пути.
fn ident(n: &Kv, scope: &str) -> Option<String> {
    let child = |c: &Kv| get(c, "child").map_or("", |v| text(v, "name")).to_string();
    match text(n, "eType") {
        "PANEL" => kids(n).into_iter().find(|a| text(a, "eType") == "PANEL_ATTRIBUTE" && text(a, "name") == "id").map(|a| format!("{scope}#{}", child(a))),
        "SNIPPET" => Some(format!("snippet {}", text(n, "name"))),
        "INCLUDE" => Some(format!("include {}", child(n).trim_end_matches("_c"))),
        t @ ("ROOT" | "STYLES" | "SCRIPTS" | "SNIPPETS") => Some(t.to_string()),
        _ => None,
    }
}

fn scope_of(n: &Kv, scope: &str) -> String {
    if text(n, "eType") == "SNIPPET" { text(n, "name").to_string() } else { scope.to_string() }
}

fn have(n: &Kv, scope: &str, out: &mut HashSet<String>) {
    out.extend(ident(n, scope));
    let scope = scope_of(n, scope);
    for c in kids(n) {
        have(c, &scope, out);
    }
}

/// Убирает из копии то, что в моде уже есть в другом месте, чтобы не задвоить id.
fn prune(n: &mut Kv, scope: &str, known: &HashSet<String>) {
    let scope = scope_of(n, scope);
    if let Some(Kv::Arr(a)) = get_mut(n, "vecChildren") {
        a.retain(|c| !ident(c, &scope).is_some_and(|i| known.contains(&i)));
    }
    for c in kids_mut(n) {
        prune(c, &scope, known);
    }
}

/// (куда вставить, что вставить) — всё, что есть у игры и чего нет у мода.
fn missing(n: &Kv, scope: &str, parent: &str, known: &HashSet<String>, out: &mut Vec<(String, Kv)>) {
    let scope = scope_of(n, scope);
    for c in kids(n) {
        match ident(c, &scope) {
            Some(i) if !known.contains(&i) => {
                let mut copy = c.clone();
                prune(&mut copy, &scope, known);
                out.push((parent.to_string(), copy));
            }
            Some(i) => missing(c, &scope, &i, known, out),
            None => missing(c, &scope, parent, known, out),
        }
    }
}

fn adopt(n: &mut Kv, new: Kv) {
    let Kv::Obj(o) = n else { return };
    if !o.iter().any(|(k, _)| k == "vecChildren") {
        let old = o.iter().position(|(k, _)| k == "child").map(|i| o.remove(i).1);
        o.push(("vecChildren".into(), Kv::Arr(old.into_iter().collect())));
    }
    if let Some(Kv::Arr(a)) = get_mut(n, "vecChildren") {
        // подключения — в начало: стили мода должны перебивать добавленные
        if text(&new, "eType") == "INCLUDE" {
            a.insert(0, new);
        } else {
            a.push(new);
        }
    }
}

fn insert(n: &mut Kv, scope: &str, parent: &str, new: &Kv) -> bool {
    if ident(n, scope).as_deref() == Some(parent) {
        // у макета и сниппета одна корневая панель (со второй игра не грузит файл), новую кладём внутрь неё
        let single = text(n, "eType") == "SNIPPET" || (text(n, "eType") == "ROOT" && text(new, "eType") == "PANEL");
        if single {
            if let Some(root) = kids_mut(n).into_iter().find(|c| text(c, "eType") == "PANEL") {
                adopt(root, new.clone());
                return true;
            }
        }
        adopt(n, new.clone());
        return true;
    }
    let scope = scope_of(n, scope);
    kids_mut(n).into_iter().any(|c| insert(c, &scope, parent, new))
}

/// Дописывает в дерево мода недостающее из дерева игры; возвращает, сколько узлов добавлено.
fn merge(game: &Kv, mine: &mut Kv) -> usize {
    let Some(g) = get(game, "m_AST").and_then(|a| get(a, "m_pRoot")) else { return 0 };
    let Some(m) = get_mut(mine, "m_AST").and_then(|a| get_mut(a, "m_pRoot")) else { return 0 };
    let mut known = HashSet::new();
    have(m, "", &mut known);
    let mut add = Vec::new();
    missing(g, "", "ROOT", &known, &mut add);
    add.iter().filter(|(parent, new)| insert(m, "", parent, new)).count()
}

fn laco(data: &[u8]) -> Option<Vec<u8>> {
    vres::blocks(data).into_iter().find(|(k, _)| k == "LaCo").map(|(_, b)| b)
}

// Build on the installed game's tree. Only take the refresh wrappers and
// on-demand stats and three includes from classic HUD++, never its old HUD or ability layouts.
pub fn rate_layout(stock: &[u8], classic: &[u8]) -> Option<Vec<u8>> {
    fn node<'a>(v: &'a Kv, key: &str) -> Option<&'a Kv> {
        if ident(v, "").as_deref() == Some(key) { return Some(v); }
        kids(v).into_iter().find_map(|c| node(c, key))
    }
    fn wrap(v: &mut Kv, template: &Kv, name: &str, targets: &[&str]) -> Option<()> {
        if let Some(Kv::Arr(a)) = get_mut(v, "vecChildren") {
            if let Some(i) = a.iter().position(|c| ident(c, "").as_deref() == Some(targets[0])) {
                let range = i..i + targets.len();
                for (c, id) in a.get(range.clone())?.iter().zip(targets) {
                    if ident(c, "").as_deref() != Some(*id) { return None; }
                }
                let mut src = node(template, &format!("#HudppRateSrc_{name}"))?.clone();
                let mir = node(template, &format!("#HudppRateMir_{name}"))?.clone();
                let Kv::Arr(k) = get_mut(&mut src, "vecChildren")? else { return None };
                k.retain(|c| text(c, "eType") == "PANEL_ATTRIBUTE");
                k.extend(a.drain(range));
                a.splice(i..i, [src, mir]);
                return Some(());
            }
        }
        kids_mut(v).into_iter().find_map(|c| wrap(c, template, name, targets))
    }
    let (format, mut data) = parse(&laco(stock)?)?;
    let (_, old) = parse(&laco(classic)?)?;
    let template = get(get(&old, "m_AST")?, "m_pRoot")?;
    let root = get_mut(get_mut(&mut data, "m_AST")?, "m_pRoot")?;
    let Kv::Arr(nodes) = get_mut(root, "vecChildren")? else { return None };
    if nodes.iter().any(|n| text(n, "eType") == "SCRIPTS") { return None; }
    let styles = nodes.iter_mut().find(|n| text(n, "eType") == "STYLES")?;
    let Kv::Arr(sheets) = get_mut(styles, "vecChildren")? else { return None };
    sheets.push(node(template, "include panorama/styles/hudpp_rate.vcss")?.clone());
    let mut scripts = node(template, "SCRIPTS")?.clone();
    let Kv::Arr(list) = get_mut(&mut scripts, "vecChildren")? else { return None };
    list.retain(|n| matches!(ident(n, "").as_deref(), Some("include panorama/scripts/hudpp_rate.vjs" | "include panorama/scripts/hudpp_stats.vjs")));
    if list.len() != 2 { return None; }
    let pos = nodes.iter().position(|n| text(n, "eType") == "STYLES")?;
    nodes.insert(pos + 1, scripts);
    let hud = nodes.iter_mut().find(|n| text(n, "name") == "CitadelHud")?;
    let core = kids_mut(hud).into_iter().find(|n| text(n, "name") == "Panel")?;
    let stats = kids_mut(core).into_iter().find(|c| ident(c, "").as_deref() == Some("#hudActivePlayerStats"))?;
    if text(stats, "name") != "CitadelHudActivePlayerStats"
        || kids(stats).iter().any(|q| text(q,"eType") != "PANEL_ATTRIBUTE") { return None; }
    *get_mut(stats, "name")? = Kv::Str("Panel".into());
    adopt(core, node(template, "#HudppRateNull")?.clone());
    wrap(core, template, "top", &["#TopBar"])?;
    wrap(core, template, "map", &["#minimap_persp", "#ZiplineBoostIcon", "#hud_aura_modifiers"])?;
    wrap(core, template, "low", &["#DataFeed", "#StatsAndModsContainer", "#AbilitiesContainer"])?;
    let mut bl = vres::blocks(stock);
    bl.iter_mut().find(|(k, _)| k == "LaCo")?.1 = write(&format, &data);
    Some(vres::container(stock, &bl))
}

/// Подгоняет макеты пака под макеты игры. Что не удалось прочитать — убирает из пака (игра возьмёт
/// свой макет и точно запустится). Возвращает (добавлено панелей, убрано макетов).
pub fn fix(files: &mut vpk::Files, game: &vpk::Files) -> (usize, usize) {
    let (mut added, mut removed) = (0, 0);
    for (path, theirs) in game {
        let Some(mine) = files.get(path) else { continue };
        // shortcut: макет мода без дерева (XML в DATA) не трогаем; если такой отстанет, дописывать в текст
        let (Some(theirs), Some(own)) = (laco(theirs), laco(mine)) else { continue };
        match (parse(&theirs), parse(&own)) {
            (Some((_, g)), Some((format, mut m))) => {
                let n = merge(&g, &mut m);
                if n > 0 {
                    let mut bl = vres::blocks(mine);
                    bl.iter_mut().filter(|(k, _)| k == "LaCo").for_each(|b| b.1 = write(&format, &m));
                    let new = vres::container(mine, &bl);
                    files.insert(path.clone(), new);
                    added += n;
                }
            }
            _ => {
                files.remove(path);
                removed += 1;
            }
        }
    }
    (added, removed)
}

#[cfg(test)]
mod t {
    use super::*;

    fn node(etype: &str, name: &str, children: Vec<Kv>) -> Kv {
        let mut o = vec![("eType".to_string(), Kv::Str(etype.into())), ("name".into(), Kv::Str(name.into()))];
        if !children.is_empty() {
            o.push(("vecChildren".into(), Kv::Arr(children)));
        }
        Kv::Obj(o)
    }
    fn panel(id: &str, mut children: Vec<Kv>) -> Kv {
        let value = node("PANEL_ATTRIBUTE_VALUE", id, vec![]);
        let attr = Kv::Obj(vec![("eType".into(), Kv::Str("PANEL_ATTRIBUTE".into())), ("name".into(), Kv::Str("id".into())), ("child".into(), value)]);
        children.insert(0, attr);
        node("PANEL", "Panel", children)
    }
    fn layout(children: Vec<Kv>) -> Kv {
        Kv::Obj(vec![("m_AST".into(), Kv::Obj(vec![("m_pRoot".into(), node("ROOT", "", children))])), ("line".into(), Kv::Int(7))])
    }

    #[test]
    fn merges_and_round_trips() {
        let game = layout(vec![panel("Mods", vec![panel("Old", vec![]), panel("mod_christmas_broker", vec![])])]);
        let mut mine = layout(vec![panel("Mods", vec![panel("Old", vec![])]), panel("HudPP", vec![])]);
        assert_eq!(merge(&game, &mut mine), 1);
        assert_eq!(merge(&game, &mut mine), 0, "второй раз добавлять нечего");
        let mut known = HashSet::new();
        have(&mine, "", &mut known);
        have(get(get(&mine, "m_AST").unwrap(), "m_pRoot").unwrap(), "", &mut known);
        assert!(known.contains("#mod_christmas_broker") && known.contains("#HudPP"));
        let format = [9u8; 16];
        assert_eq!(parse(&write(&format, &mine)), Some((format, mine)));
    }

    /// Новая панель игры лежит в безымянной корневой: в моде она должна попасть внутрь его корневой.
    #[test]
    fn keeps_one_root_panel() {
        let root_panel = |kids| node("PANEL", "Panel", kids);
        let game = layout(vec![root_panel(vec![panel("New", vec![])])]);
        let mut mine = layout(vec![root_panel(vec![])]);
        assert_eq!(merge(&game, &mut mine), 1);
        let root = get(get(&mine, "m_AST").unwrap(), "m_pRoot").unwrap();
        assert_eq!(kids(root).len(), 1);
        assert_eq!(kids(kids(root)[0]).len(), 1);
    }

    /// На настоящих файлах: VASU_GAME=...\citadel\pak01_dir.vpk VASU_PAK=мод.vpk VASU_OUT=папка
    #[test]
    #[ignore]
    fn real() {
        let var = |n| std::env::var(n).unwrap();
        let mut files = vpk::read(&var("VASU_PAK")).unwrap();
        let wanted: Vec<String> = files.keys().filter(|k| k.ends_with(".vxml_c")).cloned().collect();
        let game = vpk::read_game(&var("VASU_GAME"), &wanted.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        let result = fix(&mut files, &game);
        println!("добавлено элементов: {}, убрано макетов: {}", result.0, result.1);
        for k in game.keys().filter(|k| files.get(*k).is_some_and(|d| laco(d).is_some())) {
            let (_, tree) = parse(&laco(&files[k]).unwrap()).unwrap();
            assert_eq!(parse(&write(&[1; 16], &tree)).unwrap().1, tree, "{k}");
        }
        assert_eq!(fix(&mut files, &game), (0, 0));
        let name = std::path::Path::new(&var("VASU_PAK")).file_name().unwrap().to_string_lossy().into_owned();
        vpk::write(&format!("{}/{name}", var("VASU_OUT")), &files).unwrap();
    }
}
