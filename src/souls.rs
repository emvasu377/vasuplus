//! Цвет летящих душ: эффекты берутся из самой игры, бирюзовые цвета в них переписываются на выбранный.
//! Параметры эффекта лежат в блоке DATA деревом KV3 (версии 4 и 5); меняются только числа цветов.
//! Тем же разбором собирается VASU+ Hit Flash из файла данных игры.
use crate::{vpk, vres};

const V4: [u8; 4] = [4, 0x33, 0x56, 0x4B];
const V5: [u8; 4] = [5, 0x33, 0x56, 0x4B];

// дорожки чтения: буфер значений и буфер длинных типизированных массивов
const MAIN: usize = 0;
const AUX: usize = 1;

/// Целое в распакованных данных: (буфер, смещение)
type At = (usize, usize);

struct Rd<'a> {
    buf: &'a [Vec<u8>],
    strs: Vec<String>,
    types: At,
    lens: At,
    // позиции байтов, 2-, 4- и 8-байтных чисел для обеих дорожек
    lane: [[At; 4]; 2],
    colors: Vec<[At; 3]>,
    path: String,
    // числа и флаги вспышки и обводки по их пути в дереве
    leaves: Leaves,
    last_kind: At,
}

/// (тип, где значение, где байт типа)
type Leaves = std::collections::HashMap<String, (u8, At, At)>;

impl Rd<'_> {
    fn take(&mut self, lane: usize, size: usize) -> At {
        let i = match size { 1 => 0, 2 => 1, 4 => 2, _ => 3 };
        let at = self.lane[lane][i];
        self.lane[lane][i].1 += size;
        at
    }
    fn get<const N: usize>(&self, at: At) -> Option<[u8; N]> {
        self.buf.get(at.0)?.get(at.1..at.1 + N)?.try_into().ok()
    }
    fn int(&mut self, lane: usize) -> Option<i32> {
        let at = self.take(lane, 4);
        self.get(at).map(i32::from_le_bytes)
    }
    fn count(&mut self, lane: usize) -> Option<usize> {
        usize::try_from(self.int(lane)?).ok().filter(|n| *n < 1 << 20)
    }
    fn kind(&mut self) -> Option<u8> {
        let [mut t] = self.get::<1>(self.types)?;
        self.last_kind = self.types;
        self.types.1 += 1;
        // старший бит: дальше байт флагов
        if t & 0x80 != 0 {
            self.types.1 += 1;
            t &= 0x3F;
        }
        Some(t)
    }

    /// Возвращает позицию значения, если это целое int32: цвета лежат именно так.
    fn value(&mut self, t: u8, lane: usize, depth: u8, name: &str) -> Option<Option<At>> {
        let depth = depth.checked_sub(1)?;
        if !matches!(t, 8..=10 | 24 | 25) && (self.path.contains("m_mapDamageFlash") || self.path.starts_with(".m_OutlineColor")) {
            let i = match t { 2 | 23 => 0, 19 | 20 => 1, 6 | 11 | 12 | 21 | 22 => 2, _ => 3 };
            self.leaves.insert(self.path.clone(), (t, self.lane[lane][i], self.last_kind));
        }
        match t {
            1 | 13..=18 => {}
            2 | 23 => {
                self.take(lane, 1);
            }
            3..=5 => {
                self.take(lane, 8);
            }
            6 => {
                self.int(lane)?;
            }
            11 | 12 => return Some(Some(self.take(lane, 4))),
            19 | 20 => {
                self.take(lane, 2);
            }
            21 | 22 => {
                self.take(lane, 4);
            }
            8 | 10 | 24 | 25 => {
                let (n, sub) = match t {
                    8 => (self.count(lane)?, None),
                    10 => (self.count(lane)?, Some(self.kind()?)),
                    _ => {
                        let at = self.take(lane, 1);
                        (self.get::<1>(at)?[0] as usize, Some(self.kind()?))
                    }
                };
                let from = if t == 25 { AUX } else { lane };
                let mut ints = Vec::new();
                let len = self.path.len();
                for i in 0..n {
                    let t = match sub { Some(t) => t, None => self.kind()? };
                    self.path.push_str(&format!("[{i}]"));
                    ints.extend(self.value(t, from, depth, "")?);
                    self.path.truncate(len);
                }
                let name = name.to_ascii_lowercase();
                if (name.contains("color") || name.contains("tint")) && !name.contains("hsv") && (n == 3 || n == 4) && ints.len() >= 3 {
                    self.colors.push([ints[0], ints[1], ints[2]]);
                }
            }
            9 => {
                // в версии 5 длины объектов лежат отдельно
                let n = if self.lens.0 == usize::MAX {
                    self.count(lane)?
                } else {
                    let n = i32::from_le_bytes(self.get(self.lens)?);
                    self.lens.1 += 4;
                    usize::try_from(n).ok().filter(|n| *n < 1 << 20)?
                };
                for _ in 0..n {
                    let t = self.kind()?;
                    let id = self.int(MAIN)?;
                    let name = usize::try_from(id).ok().and_then(|i| self.strs.get(i).cloned()).unwrap_or_default();
                    let len = self.path.len();
                    self.path.push('.');
                    self.path.push_str(&name);
                    self.value(t, lane, depth, &name)?;
                    self.path.truncate(len);
                }
            }
            _ => return None,
        }
        Some(None)
    }
}

fn align(p: usize, a: usize) -> usize {
    p.div_ceil(a) * a
}

struct Tree {
    buf: Vec<Vec<u8>>,
    colors: Vec<[At; 3]>,
    leaves: Leaves,
}

/// Разбирает блок DATA. None — формат незнаком.
fn parse(k: &[u8]) -> Option<Tree> {
    let h = |p: usize| k.get(p..p + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let v5 = match k.get(..4)? { m if m == V5 => true, m if m == V4 => false, _ => return None };
    let packed = h(20)?;
    // внешние блоки в эффектах не встречаются
    if packed > 1 || h(56)? != 0 {
        return None;
    }
    let unpack = |from: usize, short: usize, size: usize| -> Option<Vec<u8>> {
        let out = if packed == 0 { k.get(from..from + size)?.to_vec() } else { crate::ru::lz4(k.get(from..from + short)?) };
        (out.len() == size).then_some(out)
    };
    let buf: Vec<Vec<u8>> = if v5 {
        let (u1, s1, u2, s2) = (h(72)?, h(76)?, h(80)?, h(84)?);
        vec![unpack(120, s1, u1)?, unpack(120 + if packed == 1 { s1 } else { u1 }, s2, u2)?]
    } else {
        vec![unpack(72, h(52)?, h(48)?)?]
    };
    let cstrings = |mut b: &[u8], n: usize| -> Option<(Vec<String>, usize)> {
        let (mut out, mut used) = (Vec::new(), 0);
        for _ in 0..n {
            let end = b.iter().position(|&c| c == 0)?;
            out.push(String::from_utf8_lossy(&b[..end]).into_owned());
            used += end + 1;
            b = &b[end + 1..];
        }
        Some((out, used))
    };
    // раскладка буфера: байты, 2-байтные, 4-байтные, 8-байтные числа
    let lanes = |buf: usize, from: usize, b1: usize, b2: usize, b4: usize, b8: usize| -> ([At; 4], usize) {
        let mut p = from + b1;
        if b2 > 0 {
            p = align(p, 2);
        }
        let two = p;
        p = align(p + b2 * 2, 4);
        let four = p;
        p += b4 * 4;
        if b8 > 0 || !v5 {
            p = align(p, 8);
        }
        ([(buf, from), (buf, two), (buf, four), (buf, p)], p + b8 * 8)
    };
    let mut r = if v5 {
        let (c1, c2, c4, c8) = (h(28)?, h(64)?, h(32)?, h(36)?);
        let (aux, _) = lanes(0, 0, c1, c2, c4, c8);
        let n = i32::from_le_bytes(buf[0].get(aux[2].1..aux[2].1 + 4)?.try_into().ok()?) as usize;
        let (strs, _) = cstrings(buf[0].get(..c1)?, n)?;
        let (main, types) = lanes(1, h(108)? * 4, h(88)?, h(92)?, h(96)?, h(100)?);
        let mut aux = aux;
        aux[2].1 += 4;
        Rd { buf: &buf, strs, types: (1, types), lens: (1, 0), lane: [main, aux], colors: vec![], path: String::new(), leaves: Leaves::new(), last_kind: (0, 0) }
    } else {
        let (mut main, end) = lanes(0, 0, h(28)?, h(64)?, h(32)?, h(36)?);
        let n = i32::from_le_bytes(buf[0].get(main[2].1..main[2].1 + 4)?.try_into().ok()?) as usize;
        main[2].1 += 4;
        let (strs, used) = cstrings(buf[0].get(end..)?, n)?;
        Rd { buf: &buf, strs, types: (0, end + used), lens: (usize::MAX, 0), lane: [main, main], colors: vec![], path: String::new(), leaves: Leaves::new(), last_kind: (0, 0) }
    };
    let t = r.kind()?;
    r.value(t, MAIN, 64, "")?;
    let (colors, leaves) = (std::mem::take(&mut r.colors), std::mem::take(&mut r.leaves));
    drop(r);
    Some(Tree { buf, colors, leaves })
}

/// Переписывает цвета в блоке DATA.
fn recolor(k: &[u8], map: &dyn Fn([u8; 3]) -> Option<[u8; 3]>) -> Option<(Vec<u8>, usize)> {
    let Tree { mut buf, colors: found, .. } = parse(k)?;
    let mut changed = 0;
    for c in found {
        let mut old = [0u8; 3];
        for (o, at) in old.iter_mut().zip(c) {
            *o = i32::from_le_bytes(buf.get(at.0)?.get(at.1..at.1 + 4)?.try_into().ok()?).clamp(0, 255) as u8;
        }
        let Some(new) = map(old) else { continue };
        for (n, at) in new.iter().zip(c) {
            buf[at.0][at.1..at.1 + 4].copy_from_slice(&i32::from(*n).to_le_bytes());
        }
        changed += 1;
    }
    Some((store(k, buf)?, changed))
}

/// Блок DATA из изменённых буферов, в LZ4, как у самой игры: несжатый она молча не берёт.
fn store(k: &[u8], buf: Vec<Vec<u8>>) -> Option<Vec<u8>> {
    let v5 = k.get(..4)? == V5;
    let head = if v5 { 120 } else { 72 };
    let mut out = k.get(..head)?.to_vec();
    let packed: Vec<Vec<u8>> = buf.iter().map(|b| crate::ru::lz4_store(b)).collect();
    let old = |p: usize| Some(u32::from_le_bytes(k.get(p..p + 4)?.try_into().ok()?) as usize);
    let (total, second, eights) = (old(48)?, old(80)?, old(100)?);
    let mut put = |p: usize, v: usize| out[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes());
    // способ LZ4, словаря нет, кадр 16 КБ
    put(20, 1);
    put(24, 16384 << 16);
    put(52, packed.iter().map(Vec::len).sum());
    if v5 {
        // Tree::set мог добавить 8-байтные числа во второй буфер
        let grown = buf[1].len() - second;
        put(48, total + grown);
        put(80, buf[1].len());
        put(100, eights + grown / 8);
        put(76, packed[0].len());
        put(84, packed[1].len());
    }
    for b in packed {
        out.extend(b);
    }
    Some(out)
}

impl Tree {
    fn num(&self, path: &str) -> Option<f64> {
        let &(t, (b, p), _) = self.leaves.get(path)?;
        let raw = |n: usize| self.buf.get(b)?.get(p..p + n);
        Some(match t {
            5 => f64::from_le_bytes(raw(8)?.try_into().ok()?),
            11 => f64::from(i32::from_le_bytes(raw(4)?.try_into().ok()?)),
            15 | 17 => 0.0,
            16 | 18 => 1.0,
            _ => return None,
        })
    }

    /// Меняет значение. 0, 1 и флаги хранятся самим байтом типа: там меняется он; другое число
    /// на месте 0 или 1 вставляется в дорожку 8-байтных (только версия 5, это учтёт store).
    fn set(&mut self, path: &str, v: f64) {
        let Some(&(t, (b, p), (kb, kp))) = self.leaves.get(path) else { return };
        let kind = match t {
            5 => return self.buf[b][p..p + 8].copy_from_slice(&v.to_le_bytes()),
            11 => return self.buf[b][p..p + 4].copy_from_slice(&(v as i32).to_le_bytes()),
            13 | 14 => if v == 0.0 { 14 } else { 13 },
            17 | 18 if v == 0.0 => 17,
            17 | 18 if v == 1.0 => 18,
            17 | 18 => {
                self.buf[b].splice(p..p, v.to_le_bytes());
                // сдвигаем всё, что дальше; на том же месте дорожки — только то, что читается позже
                for l in self.leaves.values_mut() {
                    let later = l.2 .1 > kp;
                    if l.1 .0 == b && (l.1 .1 > p || l.1 .1 == p && later) {
                        l.1 .1 += 8;
                    }
                    if l.2 .0 == b && l.2 .1 >= p {
                        l.2 .1 += 8;
                    }
                }
                let at = (kb, if kb == b { kp + 8 } else { kp });
                self.buf[at.0][at.1] = (self.buf[at.0][at.1] & 0xC0) | 5;
                self.leaves.insert(path.to_string(), (5, (b, p), at));
                return;
            }
            _ => return,
        };
        let byte = &mut self.buf[kb][kp];
        *byte = (*byte & 0xC0) | kind;
    }
}

const OUTLINES: [(&str, [u8; 3]); 6] = [
    ("EnemyHero", [255, 170, 0]), ("Enemy", [255, 200, 0]), ("Friend", [91, 206, 250]),
    ("Neutral", [180, 180, 180]), ("Team1", [255, 215, 100]), ("Team2", [255, 185, 0]),
];

/// Вспышка урона становится одноцветной и ровной: 0.2 с, без шипов, прозрачность падает до нуля.
fn recolor_flash(d: &mut Tree, color: [u8; 3]) -> Option<()> {
    for (name, rgb) in OUTLINES {
        for (i, c) in rgb.into_iter().enumerate() {
            d.set(&format!(".m_OutlineColor{name}[{i}]"), c.into());
        }
    }
    for kind in ["BulletDamage", "CritDamage", "TechDamage"] {
        let base = format!(".m_mapDamageFlash.EFlashType_{kind}");
        d.num(&format!("{base}.m_ColorGradient.m_Stops[0].m_Color[0]"))?;
        d.set(&format!("{base}.m_flDuration"), 0.2);
        // игра ставит здесь 0, и вспышка гаснет совсем
        d.set(&format!("{base}.m_flBrightnessInLightSensitivityMode"), 1.7);
        for flag in ["m_bFlashHit", "m_bFlashHitAnimateRadius", "m_bFlashHitSpikes"] {
            d.set(&format!("{base}.{flag}"), 0.0);
        }
        for i in 0.. {
            let stop = format!("{base}.m_ColorGradient.m_Stops[{i}]");
            let Some(pos) = d.num(&format!("{stop}.m_flPosition")) else { break };
            for (c, v) in color.into_iter().enumerate() {
                d.set(&format!("{stop}.m_Color[{c}]"), v.into());
            }
            d.set(&format!("{stop}.m_Color[3]"), (255.0 * (1.0 - pos)).round());
        }
        for (curve, top) in [("m_AlphaAnimationCurve", 1.0), ("m_RadiusScaleAnimationCurve", 0.5)] {
            for i in 0.. {
                let point = format!("{base}.{curve}.m_spline[{i}]");
                let Some(x) = d.num(&format!("{point}.x")) else { break };
                d.set(&format!("{point}.y"), top * (1.0 - x));
                d.set(&format!("{point}.m_flSlopeIncoming"), -top);
                d.set(&format!("{point}.m_flSlopeOutgoing"), -top);
            }
        }
        d.set(&format!("{base}.m_RadiusScaleAnimationCurve.m_vDomainMaxs[1]"), 0.5);
    }
    Some(())
}

const DATA_FILE: &str = "scripts/generic_data.vdata_c";

/// Пак VASU+ Hit Flash из файла данных установленной игры: баланс и предметы остаются игровыми.
pub fn hit_flash(game_pak: &str, color: [u8; 3]) -> Result<vpk::Files, String> {
    let mut files = vpk::read_game(game_pak, &[DATA_FILE])?;
    let data = files.get(DATA_FILE).ok_or("в игре нет файла данных для вспышки")?;
    let mut blocks = vres::blocks(data);
    let new = blocks.iter_mut().find(|(k, _)| k == "DATA").and_then(|d| {
        let mut tree = parse(&d.1)?;
        recolor_flash(&mut tree, color)?;
        d.1 = store(&d.1, tree.buf)?;
        Some(())
    });
    new.ok_or("вспышка урона в игре изменилась: Hit Flash не поставить")?;
    let out = vres::container(data, &blocks);
    files.insert(DATA_FILE.into(), out);
    Ok(files)
}

fn hsv(c: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|x| f32::from(x) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    [5.0, 3.0, 1.0].map(|o| {
        let k = (o + h / 60.0) % 6.0;
        (255.0 * (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0))).round() as u8
    })
}

/// Бирюзовый цвет души -> выбранный, с сохранением яркости; остальные (вражеский оранжевый) не трогаем.
fn shade(c: [u8; 3], to: [u8; 3]) -> Option<[u8; 3]> {
    let (h, s, v) = hsv(c);
    if !(75.0..=205.0).contains(&h) || s < 0.25 || v < 0.05 {
        return None;
    }
    let (th, ts, tv) = hsv(to);
    Some(from_hsv(th, (s * ts * 1.25).min(1.0), v * tv))
}

fn is_soul(k: &str) -> bool {
    // «claim» той же семьи есть и у аптечек: их не красим
    k.ends_with(".vpcf_c")
        && !k.contains("spirit_orb_dropped_claim")
        && ["particles/generic/spirit_orb_", "particles/generic/gain_gold_orb", "particles/environment/spirit_orb_dropped"].iter().any(|p| k.starts_with(p))
}

/// Пак с эффектами душ нужного цвета из файлов игры.
pub fn pack(game_pak: &str, to: [u8; 3]) -> Result<vpk::Files, String> {
    let names = vpk::names(game_pak)?;
    let wanted: Vec<&str> = names.iter().map(String::as_str).filter(|k| is_soul(k)).collect();
    let mut files = vpk::Files::new();
    for (path, data) in vpk::read_game(game_pak, &wanted)? {
        let mut blocks = vres::blocks(&data);
        let Some(d) = blocks.iter_mut().find(|(k, _)| k == "DATA") else { continue };
        // незнакомый формат остаётся как в игре
        let Some((new, changed)) = recolor(&d.1, &|c| shade(c, to)) else { continue };
        if changed > 0 {
            d.1 = new;
            files.insert(path, vres::container(&data, &blocks));
        }
    }
    if files.is_empty() {
        return Err("эффекты душ в игре изменились: цвет не поставить".into());
    }
    Ok(files)
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn shades() {
        assert_eq!(shade([45, 236, 159], [255, 0, 0]).map(|c| (c[0], c[1] < 60)), Some((236, true)));
        assert_eq!(shade([255, 158, 93], [255, 0, 0]), None, "вражеский оранжевый не трогаем");
        assert_eq!(shade([0, 0, 0], [255, 0, 0]), None);
    }

    /// VASU_TEST_GAME=.../citadel/pak01_dir.vpk cargo test -- --ignored flash_pack
    #[test]
    #[ignore]
    fn flash_pack() {
        let game = std::env::var("VASU_TEST_GAME").unwrap();
        let tree = |files: &vpk::Files| parse(&vres::blocks(&files[DATA_FILE]).into_iter().find(|(k, _)| k == "DATA").unwrap().1).unwrap();
        let old = tree(&vpk::read_game(&game, &[DATA_FILE]).unwrap());
        let files = hit_flash(&game, [255, 40, 200]).unwrap();
        let new = tree(&files);
        assert_eq!(old.leaves.len(), new.leaves.len(), "структура та же");
        // вставленные числа не сдвинули соседние
        assert_eq!(new.num(".m_mapDamageFlash.EFlashType_CritDamage.m_flBrightness"), old.num(".m_mapDamageFlash.EFlashType_CritDamage.m_flBrightness"));
        for kind in ["BulletDamage", "CritDamage", "TechDamage"] {
            let base = format!(".m_mapDamageFlash.EFlashType_{kind}");
            assert_eq!(new.num(&format!("{base}.m_flDuration")), Some(0.2), "{kind}");
            assert_eq!(new.num(&format!("{base}.m_flBrightnessInLightSensitivityMode")), Some(1.7), "{kind}");
            assert_eq!(new.num(&format!("{base}.m_ColorGradient.m_Stops[0].m_Color[1]")), Some(40.0), "{kind}");
            assert!(new.num(&format!("{base}.m_bFlashHit")).is_none(), "флаг читается как bool");
            assert!(new.leaves.get(&format!("{base}.m_bFlashHit")).is_none_or(|l| l.0 == 14), "{kind}");
        }
        assert_eq!(new.num(".m_OutlineColorEnemy[1]"), Some(200.0));
        if let Ok(out) = std::env::var("VASU_TEST_OUT") {
            vpk::write(&out, &files).unwrap();
        }
    }

    /// на настоящей игре: VASU_TEST_GAME=.../citadel/pak01_dir.vpk cargo test -- --ignored soul_pack
    #[test]
    #[ignore]
    fn soul_pack() {
        let game = std::env::var("VASU_TEST_GAME").unwrap();
        let names = vpk::names(&game).unwrap();
        let wanted: Vec<&str> = names.iter().map(String::as_str).filter(|k| is_soul(k)).collect();
        for (path, data) in vpk::read_game(&game, &wanted).unwrap() {
            let d = vres::blocks(&data).into_iter().find(|(k, _)| k == "DATA").unwrap().1;
            let (new, n) = recolor(&d, &|c| shade(c, [255, 0, 0])).unwrap_or_else(|| panic!("{path}: не прочитан"));
            // переписанный блок читается снова, и бирюзового в нём не осталось
            assert_eq!(recolor(&new, &|c| shade(c, [255, 0, 0])).unwrap().1, 0, "{path}");
            // вражеские эффекты отличаются только HSV-сдвигом, его не переписываем
            if path.ends_with("spirit_orb_ambient_enemy.vpcf_c") || path.ends_with("spirit_orb_ambient_hit_enemy.vpcf_c") {
                assert_eq!(n, 0, "{path}");
            }
            println!("{path}: {n}");
        }
        assert!(pack(&game, [255, 0, 0]).unwrap().len() >= 20);
    }
}
