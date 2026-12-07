//! Контейнер ресурса Source 2: чтение и запись блоков.

fn u32_at(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]])
}

pub fn blocks(b: &[u8]) -> Vec<(String, Vec<u8>)> {
    let (off, count) = (u32_at(b, 8) as usize, u32_at(b, 12) as usize);
    (0..count)
        .map(|i| {
            let p = 8 + off + i * 12;
            let (o, size) = (u32_at(b, p + 4) as usize, u32_at(b, p + 8) as usize);
            (String::from_utf8_lossy(&b[p..p + 4]).into_owned(), b[p + 4 + o..p + 4 + o + size].to_vec())
        })
        .collect()
}

pub fn container(original: &[u8], bl: &[(String, Vec<u8>)]) -> Vec<u8> {
    let head = 16 + 12 * bl.len();
    let (mut body, mut table) = (Vec::new(), Vec::new());
    for (i, (kind, data)) in bl.iter().enumerate() {
        let pad = (16 - (head + body.len()) % 16) % 16;
        body.extend(std::iter::repeat_n(0u8, pad));
        let field = 16 + 12 * i + 4;
        table.extend_from_slice(kind.as_bytes());
        table.extend_from_slice(&((head + body.len() - field) as u32).to_le_bytes());
        table.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&((head + body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&original[4..8]);
    out.extend_from_slice(&8u32.to_le_bytes());
    out.extend_from_slice(&(bl.len() as u32).to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&body);
    out
}

/// Правка текста блока DATA (скрипты panorama): f получает исходник, возвращает новый.
pub fn edit_data(data: &[u8], f: impl FnOnce(String) -> Result<String, String>) -> Result<Vec<u8>, String> {
    let mut bl = blocks(data);
    let d = bl.iter().position(|(k, _)| k == "DATA").ok_or("в ресурсе нет блока DATA")?;
    let src = String::from_utf8_lossy(&bl[d].1).into_owned();
    bl[d].1 = f(src)?.into_bytes();
    Ok(container(data, &bl))
}

