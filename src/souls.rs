//! Цвет летящих душ: эффекты берутся из самой игры, бирюзовые цвета в них переписываются на выбранный.
//! Параметры эффекта лежат в блоке DATA деревом KV3 (версии 4 и 5); меняются только числа цветов.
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
}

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
                for _ in 0..n {
                    let t = match sub { Some(t) => t, None => self.kind()? };
                    ints.extend(self.value(t, from, depth, "")?);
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
                    self.value(t, lane, depth, &name)?;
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

/// Переписывает цвета в блоке DATA; пишет его без сжатия. None — формат незнаком.
fn recolor(k: &[u8], map: &dyn Fn([u8; 3]) -> Option<[u8; 3]>) -> Option<(Vec<u8>, usize)> {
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
        Rd { buf: &buf, strs, types: (1, types), lens: (1, 0), lane: [main, aux], colors: vec![] }
    } else {
        let (mut main, end) = lanes(0, 0, h(28)?, h(64)?, h(32)?, h(36)?);
        let n = i32::from_le_bytes(buf[0].get(main[2].1..main[2].1 + 4)?.try_into().ok()?) as usize;
        main[2].1 += 4;
        let (strs, used) = cstrings(buf[0].get(end..)?, n)?;
        Rd { buf: &buf, strs, types: (0, end + used), lens: (usize::MAX, 0), lane: [main, main], colors: vec![] }
    };
    let t = r.kind()?;
    r.value(t, MAIN, 64, "")?;
    let found = std::mem::take(&mut r.colors);
    drop(r);

    let mut buf = buf;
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

    let head = if v5 { 120 } else { 72 };
    let mut out = k.get(..head)?.to_vec();
    let mut put = |p: usize, v: usize| out[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes());
    // без сжатия: способ, словарь и размер кадра нулевые
    put(20, 0);
    put(24, 0);
    put(52, buf.iter().map(Vec::len).sum());
    if v5 {
        put(76, 0);
        put(84, 0);
    }
    for b in buf {
        out.extend(b);
    }
    Some((out, changed))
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
