//! Минимальный VPK v1/v2: чтение и запись однофайлового пакета.
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};

pub type Files = BTreeMap<String, Vec<u8>>;
type R<T> = Result<T, String>;

fn u16_at(b: &[u8], p: usize) -> R<u16> {
    b.get(p..p + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| "vpk обрезан".into())
}
fn u32_at(b: &[u8], p: usize) -> R<u32> {
    b.get(p..p + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| "vpk обрезан".into())
}

struct Entry {
    path: String,
    crc: u32,
    pre: Vec<u8>,
    arch: u16,
    off: u32,
    size: u32,
}

/// Дерево каталога: (смещение начала данных, записи).
fn tree(b: &[u8]) -> R<(usize, Vec<Entry>)> {
    if u32_at(b, 0)? != 0x55AA1234 {
        return Err("это не vpk".into());
    }
    let ver = u32_at(b, 4)?;
    let tsize = u32_at(b, 8)? as usize;
    let mut pos = if ver == 2 { 28 } else { 12 };
    let data_start = pos + tsize;
    let s = |pos: &mut usize| -> R<String> {
        let end = b[*pos..].iter().position(|&c| c == 0).ok_or("vpk обрезан")? + *pos;
        let r = String::from_utf8_lossy(&b[*pos..end]).into_owned();
        *pos = end + 1;
        Ok(r)
    };
    let mut out = Vec::new();
    loop {
        let ext = s(&mut pos)?;
        if ext.is_empty() {
            break;
        }
        loop {
            let folder = s(&mut pos)?;
            if folder.is_empty() {
                break;
            }
            loop {
                let name = s(&mut pos)?;
                if name.is_empty() {
                    break;
                }
                let crc = u32_at(b, pos)?;
                let pre = u16_at(b, pos + 4)? as usize;
                let arch = u16_at(b, pos + 6)?;
                let off = u32_at(b, pos + 8)?;
                let size = u32_at(b, pos + 12)?;
                pos += 18;
                let pre_b = b.get(pos..pos + pre).ok_or("vpk обрезан")?.to_vec();
                pos += pre;
                let path = if folder == " " { format!("{name}.{ext}") } else { format!("{folder}/{name}.{ext}") };
                out.push(Entry { path, crc, pre: pre_b, arch, off, size });
            }
        }
    }
    Ok((data_start, out))
}

pub fn read(path: &str) -> R<Files> {
    let b = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    read_bytes(&b)
}

pub fn read_bytes(b: &[u8]) -> R<Files> {
    let (ds, ents) = tree(b)?;
    let mut files = Files::new();
    for e in ents {
        if e.arch != 0x7FFF {
            return Err("многочастный vpk".into());
        }
        let (o, n) = (ds + e.off as usize, e.size as usize);
        let mut data = e.pre;
        data.extend_from_slice(b.get(o..o + n).ok_or("vpk обрезан")?);
        if crc32fast::hash(&data) != e.crc {
            return Err(format!("crc {}", e.path));
        }
        files.insert(e.path, data);
    }
    Ok(files)
}

pub fn write(path: &str, files: &Files) -> R<()> {
    // ext -> folder -> [(name, path)], в порядке отсортированных путей
    let mut tree: Vec<(String, Vec<(String, Vec<(String, &String)>)>)> = Vec::new();
    for p in files.keys() {
        let (folder, base) = match p.rfind('/') { Some(i) => (&p[..i], &p[i + 1..]), None => ("", p.as_str()) };
        let (name, ext) = match base.rfind('.') { Some(i) => (&base[..i], &base[i + 1..]), None => ("", base) };
        let folder = if folder.is_empty() { " " } else { folder };
        let ei = match tree.iter().position(|(e, _)| e == ext) {
            Some(i) => i,
            None => { tree.push((ext.to_string(), Vec::new())); tree.len() - 1 }
        };
        let fs_ = &mut tree[ei].1;
        let fi = match fs_.iter().position(|(f, _)| f == folder) {
            Some(i) => i,
            None => { fs_.push((folder.to_string(), Vec::new())); fs_.len() - 1 }
        };
        fs_[fi].1.push((name.to_string(), p));
    }
    let (mut t, mut body) = (Vec::new(), Vec::new());
    let z = |v: &mut Vec<u8>, s: &str| { v.extend_from_slice(s.as_bytes()); v.push(0) };
    for (ext, folders) in &tree {
        z(&mut t, ext);
        for (folder, names) in folders {
            z(&mut t, folder);
            for (name, p) in names {
                let d = &files[*p];
                z(&mut t, name);
                t.extend_from_slice(&crc32fast::hash(d).to_le_bytes());
                t.extend_from_slice(&0u16.to_le_bytes());
                t.extend_from_slice(&0x7FFFu16.to_le_bytes());
                t.extend_from_slice(&(body.len() as u32).to_le_bytes());
                t.extend_from_slice(&(d.len() as u32).to_le_bytes());
                t.extend_from_slice(&0xFFFFu16.to_le_bytes());
                body.extend_from_slice(d);
            }
            t.push(0);
        }
        t.push(0);
    }
    t.push(0);
    let mut out = Vec::with_capacity(12 + t.len() + body.len());
    out.extend_from_slice(&0x55AA1234u32.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(t.len() as u32).to_le_bytes());
    out.extend_from_slice(&t);
    out.extend_from_slice(&body);
    fs::write(path, out).map_err(|e| format!("{path}: {e}"))
}

/// Только список путей (годится и для многочастных pakNN_dir.vpk).
pub fn names(path: &str) -> R<Vec<String>> {
    let mut f = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut b = Vec::new();
    if path.ends_with("_dir.vpk") {
        f.take(1 << 26).read_to_end(&mut b).map_err(|e| e.to_string())?;
    } else {
        f.read_to_end(&mut b).map_err(|e| e.to_string())?;
    }
    Ok(tree(&b)?.1.into_iter().map(|e| e.path).collect())
}

/// Файлы из многочастного pakNN_dir.vpk игры (v2).
pub fn read_game(dir_path: &str, wanted: &[&str]) -> R<Files> {
    let b = fs::read(dir_path).map_err(|e| format!("{dir_path}: {e}"))?;
    let (ds, ents) = tree(&b)?;
    let base = &dir_path[..dir_path.len() - "_dir.vpk".len()];
    let mut out = Files::new();
    for e in ents {
        if !wanted.contains(&e.path.as_str()) {
            continue;
        }
        let mut data = e.pre;
        if e.arch == 0x7FFF {
            let o = ds + e.off as usize;
            data.extend_from_slice(b.get(o..o + e.size as usize).ok_or("vpk обрезан")?);
        } else {
            let mut f = fs::File::open(format!("{base}_{:03}.vpk", e.arch)).map_err(|e| e.to_string())?;
            f.seek(SeekFrom::Start(e.off as u64)).map_err(|e| e.to_string())?;
            let mut buf = vec![0; e.size as usize];
            f.read_exact(&mut buf).map_err(|e| e.to_string())?;
            data.extend_from_slice(&buf);
        }
        out.insert(e.path, data);
    }
    Ok(out)
}

#[cfg(test)]
mod t {
    #[test]
    fn roundtrip() {
        let d = std::env::temp_dir().join("vasu_vpk_test.vpk");
        let p = d.to_str().unwrap();
        let mut f = super::Files::new();
        f.insert("sounds/a/x.vsnd_c".into(), b"12345".to_vec());
        f.insert("root.txt".into(), b"r".to_vec());
        f.insert("sounds/a/y.vsnd_c".into(), vec![]);
        super::write(p, &f).unwrap();
        assert_eq!(super::read(p).unwrap(), f);
        let mut n = super::names(p).unwrap();
        n.sort();
        assert_eq!(n, vec!["root.txt", "sounds/a/x.vsnd_c", "sounds/a/y.vsnd_c"]);
    }
}
