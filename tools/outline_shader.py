"""Собирает толстую жёлтую обводку врагов в lib/emvasu_outlines.vpk из шейдера самой игры.

Запуск после обновления игры (если обводка сломалась): python outline_shader.py <Source2Viewer-CLI.exe>
Нужны: pip install zstandard; из exe берётся zstd-словарь Valve для шейдеров.
"""
import ctypes as C, math, struct, sys, os
import zstandard

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GAME = r'C:\- Steam\steamapps\common\Deadlock\game\citadel'
SH = 'shaders/vfx/generate_outlines_pc_50_ps.vcs'
LIB = ROOT + '/lib/emvasu_outlines.vpk'
WIDTH = 2.0  # во сколько раз толще, чем в игре

HLSL = '''
cbuffer C0 : register(b0) { float4 c0[2]; };
cbuffer C1 : register(b1) { float4 c1[21]; };
cbuffer C2 : register(b2) { float4 c2[300]; };
Texture2D<float4> t0 : register(t0);   // ближайший пиксель контура
Texture2D<float4> t1 : register(t1);
float4 main(float4 pos : SV_Position) : SV_Target {
    int2 p = int2(pos.xy);
    float2 m = t1.Load(int3(p, 0)).xy;
    if (m.x * m.y == 0) return 0;
    int2 s = int2(m * c1[20].zw);
    float seed = t0.Load(int3(s, 0)).x;
    float sgn = t0.Load(int3(p, 0)).x == seed ? -1.0 : 1.0;
    int idx = min(max(int(seed * 255.0), 0), 127);
    float w = (idx >= 2 ? c2[idx - 2 + 174].y : c0[0].y) * WIDTH;
    float2 d = float2(s - p);
    float a = saturate(w - abs(sqrt(dot(d, d)) * sgn - w * c0[0].z));
    float4 col = c2[idx + 45];
    a *= c0[0].w * col.w;
    // красные обводки (враги, в том числе свой цвет врага из настроек игры) -> жёлтые
    float3 rgb = (col.r > col.g * 2 && col.r > col.b * 2) ? float3(1.0, 0.75, 0.0) : col.rgb;
    return float4(a * rgb, a);
}
'''


def md5_block(state, block):
    a, b, c, d = state
    x = struct.unpack('<16I', block)
    rot = [7, 12, 17, 22] * 4 + [5, 9, 14, 20] * 4 + [4, 11, 16, 23] * 4 + [6, 10, 15, 21] * 4
    for i in range(64):
        if i < 16: f, g = (b & c) | (~b & d), i
        elif i < 32: f, g = (d & b) | (~d & c), (5 * i + 1) % 16
        elif i < 48: f, g = b ^ c ^ d, (3 * i + 5) % 16
        else: f, g = c ^ (b | ~d), (7 * i) % 16
        f = (f + a + int(abs(math.sin(i + 1)) * 2 ** 32) + x[g]) & 0xffffffff
        a, d, c = d, c, b
        b = (b + ((f << rot[i]) | (f >> (32 - rot[i])))) & 0xffffffff
    return [(v + w) & 0xffffffff for v, w in zip(state, (a, b, c, d))]


def dxbc_hash(blob):
    """Контрольная сумма DXBC: MD5 со своим хвостом."""
    data = blob[20:]
    n, state = len(data), [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476]
    full = n - n % 64
    for i in range(0, full, 64):
        state = md5_block(state, data[i:i + 64])
    tail, bits = data[full:], struct.pack('<I', n * 8 & 0xffffffff)
    end = struct.pack('<I', (n * 2 | 1) & 0xffffffff)
    if len(tail) >= 56:
        state = md5_block(state, (tail + b'\x80').ljust(64, b'\0'))
        state = md5_block(state, bits + bytes(56) + end)
    else:
        state = md5_block(state, bits + (tail + b'\x80').ljust(56, b'\0') + end)
    return struct.pack('<4I', *state)


def blob_bytes(blob):
    vt = C.cast(C.cast(blob, C.POINTER(C.c_void_p))[0], C.POINTER(C.c_void_p))
    ptr = C.WINFUNCTYPE(C.c_void_p, C.c_void_p)(vt[3])
    size = C.WINFUNCTYPE(C.c_size_t, C.c_void_p)(vt[4])
    return C.string_at(ptr(blob), size(blob))


def compile_ps():
    dll, code, err = C.WinDLL('d3dcompiler_47'), C.c_void_p(), C.c_void_p()
    src = HLSL.replace('WIDTH', str(WIDTH)).encode()
    hr = dll.D3DCompile(src, C.c_size_t(len(src)), None, None, None, b'main', b'ps_5_0', 1 << 15, 0, C.byref(code), C.byref(err))
    assert hr == 0, blob_bytes(err).decode() if err else hr
    raw, out = blob_bytes(code), C.c_void_p()
    assert dll.D3DStripShader(raw, C.c_size_t(len(raw)), 1 | 2 | 4, C.byref(out)) == 0
    return blob_bytes(out)


def pad(blob, size):
    """Добивает шейдер nop-ами до size: размеры в файле .vcs остаются прежними."""
    count = struct.unpack_from('<I', blob, 28)[0]
    offs = struct.unpack_from('<%dI' % count, blob, 32)
    chunks = [[blob[o:o + 4], blob[o + 8:o + 8 + struct.unpack_from('<I', blob, o + 4)[0]]] for o in offs]
    nops = size - len(blob)
    assert nops >= 0 and nops % 4 == 0, 'шейдер вышел больше игрового: %d > %d' % (len(blob), size)
    shex = next(c for c in chunks if c[0] in (b'SHEX', b'SHDR'))
    body = shex[1]
    assert body[-4:] == struct.pack('<I', 0x0100003E), 'в конце ждём ret'
    body = body[:-4] + struct.pack('<I', 0x0100003A) * (nops // 4) + body[-4:]
    shex[1] = body[:4] + struct.pack('<I', len(body) // 4) + body[8:]
    out, offsets, pos = b'', [], 32 + 4 * count
    for name, data in chunks:
        offsets.append(pos)
        out += name + struct.pack('<I', len(data)) + data
        pos += 8 + len(data)
    res = bytearray(blob[:24] + struct.pack('<II%dI' % count, pos, count, *offsets) + out)
    res[4:20] = dxbc_hash(bytes(res))
    return bytes(res)


def check_d3d(blob):
    """Настоящий D3D11 (программный WARP) принимает шейдер: проверяет и код, и контрольную сумму."""
    dev = C.c_void_p()
    assert C.WinDLL('d3d11').D3D11CreateDevice(None, 5, None, 0, None, 0, 7, C.byref(dev), None, None) == 0
    vt = C.cast(C.cast(dev, C.POINTER(C.c_void_p))[0], C.POINTER(C.c_void_p))
    create = C.WINFUNCTYPE(C.c_long, C.c_void_p, C.c_char_p, C.c_size_t, C.c_void_p, C.POINTER(C.c_void_p))(vt[15])
    ps = C.c_void_p()
    hr = create(dev, blob, len(blob), None, C.byref(ps))
    assert hr == 0, 'D3D11 отверг шейдер: %x' % (hr & 0xffffffff)


def stock_vcs():
    p = GAME + r'\shaders_pc_dir.vpk'
    with open(p, 'rb') as f:
        _, ver, tree = struct.unpack('<III', f.read(12))
        head = 28 if ver == 2 else 12
        f.seek(head)
        t, i = f.read(tree), 0

        def s():
            nonlocal i
            e = t.index(0, i)
            r, i = t[i:e].decode(), e + 1
            return r
        while ext := s():
            while folder := s():
                while name := s():
                    _, pre, arc, off, ln, _ = struct.unpack_from('<IHHIIH', t, i)
                    i += 18 + pre
                    if '%s/%s.%s' % (folder, name, ext) == SH:
                        with open(p if arc == 0x7fff else p.replace('_dir', '_%03d' % arc), 'rb') as a:
                            a.seek(off + (head + tree if arc == 0x7fff else 0))
                            return a.read(ln)
    raise SystemExit('в игре нет ' + SH)


def build(vrf_exe):
    exe = open(vrf_exe, 'rb').read()
    at = exe.index(bytes.fromhex('37a430ec87fac22b'))   # словарь 0x2bc2fa87, длина перед ним
    dic = zstandard.ZstdCompressionDict(exe[at:at + struct.unpack_from('<I', exe, at - 4)[0]])
    raw = stock_vcs()
    # блок с программами идёт последним и сжат со словарём
    start = next(j for j in range(len(raw)) if raw[j:j + 4] == b'\x28\xb5\x2f\xfd' and zstandard.get_frame_parameters(raw[j:]).dict_id)
    assert struct.unpack_from('<I', raw, start - 4)[0] == len(raw) - start, 'формат .vcs изменился'
    code = zstandard.ZstdDecompressor(dict_data=dic).decompress(raw[start:])
    progs, k = [], 0
    while k < len(code):
        assert code[k:k + 4] == b'DXBC'
        n = struct.unpack_from('<I', code, k + 24)[0]
        progs.append((k, n))
        k += n
    # нужная программа: единственная, что читает таблицу цветов cbuffer[300]
    cb300 = struct.pack('<I', 300)
    hit = [(k, n) for k, n in progs if cb300 in code[k:k + n]]
    assert len(hit) == 1, 'шейдер обводки изменился: %d кандидатов' % len(hit)
    k, n = hit[0]
    assert dxbc_hash(code[k:k + n]) == code[k + 4:k + 20], 'контрольная сумма игрового шейдера не сошлась'
    new = pad(compile_ps(), n)
    check_d3d(new)
    code = code[:k] + new + code[k + n:]
    packed = zstandard.ZstdCompressor(level=19, dict_data=dic).compress(code)
    assert zstandard.ZstdDecompressor(dict_data=dic).decompress(packed) == code
    return raw[:start - 4] + struct.pack('<I', len(packed)) + packed


if __name__ == '__main__':
    sys.path.insert(0, r'E:\Claude Code\Vindicta-Scope-Merged')
    import vpk
    files = vpk.read(LIB)
    files[SH] = build(sys.argv[1])
    vpk.write(LIB, files)
    print('ok', {k: len(v) for k, v in files.items()})
