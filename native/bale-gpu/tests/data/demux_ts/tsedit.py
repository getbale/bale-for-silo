"""Transport stream edits for demux_ts's test fixtures (written from ISO/IEC 13818-1).

usage: tsedit.py thdcore <in> <out>          Blu-ray style TrueHD: the AC-3 track's PES move into the
                                             TrueHD PID (TrueHD PES become stream_id 0xFD/extension
                                             0x72, AC-3 PES 0xFD/0x76); the AC-3 entry leaves the PMT
       tsedit.py regroup merge <n> <in> <out>     n video access units per PES (PES header of the
                                                  first, length 0)
       tsedit.py regroup straddle <k> <in> <out>  each video PES boundary k bytes after an access
                                                  unit start; a PES carries the pts/dts of the first
                                                  access unit starting in it, none if none does
188- or 192-byte packets (thdcore), 188 (regroup). Other PIDs' packets stay where they were."""
import sys


def read(path):
    d = open(path, "rb").read()
    n = 192 if len(d) > 196 and d[4] == 0x47 and d[196] == 0x47 else 188
    pre = n - 188
    return [(d[i:i + pre], bytearray(d[i + pre:i + n])) for i in range(0, len(d) - n + 1, n)]


def write(path, pk):
    open(path, "wb").write(b"".join(bytes(a) + bytes(p) for a, p in pk))


def pid_of(p):
    return ((p[1] & 0x1F) << 8) | p[2]


def payload_off(p):
    afc = (p[3] >> 4) & 3
    off = 4 + (1 + p[4] if afc & 2 else 0)
    return off if afc & 1 else 188


def crc32_mpeg(data):
    c = 0xFFFFFFFF
    for b in data:
        c ^= b << 24
        for _ in range(8):
            c = ((c << 1) ^ 0x04C11DB7) & 0xFFFFFFFF if c & 0x80000000 else (c << 1) & 0xFFFFFFFF
    return c


def pmt_section(p):
    o = payload_off(p)
    o += 1 + p[o]
    sl = ((p[o + 1] & 0x0F) << 8) | p[o + 2]
    return o, bytes(p[o:o + 3 + sl - 4])


def pmt_entries(sec):
    pil = ((sec[10] & 0x0F) << 8) | sec[11]
    i, ents = 12 + pil, []
    while i + 5 <= len(sec):
        el = ((sec[i + 3] & 0x0F) << 8) | sec[i + 4]
        ents.append((sec[i], ((sec[i + 1] & 0x1F) << 8) | sec[i + 2], sec[i:i + 5 + el]))
        i += 5 + el
    return sec[:12 + pil], ents


def pmt_pids(pk):
    out = set()
    for _, p in pk:
        if pid_of(p) == 0 and p[1] & 0x40:
            o, sec = pmt_section(p)
            for i in range(8, len(sec), 4):
                if (sec[i] << 8) | sec[i + 1]:
                    out.add(((sec[i + 2] & 0x1F) << 8) | sec[i + 3])
    return out


def enc33(v, mark):
    return bytes([(mark << 4) | (((v >> 30) & 7) << 1) | 1, (v >> 22) & 0xFF, (((v >> 15) & 0x7F) << 1) | 1,
                  (v >> 7) & 0xFF, ((v & 0x7F) << 1) | 1])


def dec33(b):
    return (((b[0] >> 1) & 7) << 30) | (b[1] << 22) | ((b[2] >> 1) << 15) | (b[3] << 7) | (b[4] >> 1)


def parse_pes(buf):
    f, hl = buf[7], buf[8]
    pts = dec33(buf[9:14]) if f & 0x80 else None
    dts = dec33(buf[14:19]) if f & 0x40 else pts
    return pts, dts, bytes(buf[9 + hl:])


def packetise(pid, data, cc):
    out, first = [], True
    while data:
        chunk = data[:184]
        p = bytearray([0x47, (0x40 if first else 0) | (pid >> 8), pid & 0xFF, 0x10 | (cc & 15)])
        if len(chunk) < 184:
            stuff = 184 - len(chunk)
            p[3] = 0x30 | (cc & 15)
            p += b"\x00" if stuff == 1 else bytes([stuff - 1, 0]) + b"\xff" * (stuff - 2)
        p += chunk
        out.append(p)
        data = data[len(chunk):]
        cc, first = cc + 1, False
    return out, cc


def collect_pes(pk, pids):
    """{pid: [(first packet index, payload bytes)]}"""
    pes, cur = {pid: [] for pid in pids}, {}
    for i, (_, p) in enumerate(pk):
        pid = pid_of(p)
        if pid in pes:
            if p[1] & 0x40:
                cur[pid] = [i, bytearray()]
                pes[pid].append(cur[pid])
            if pid in cur:
                cur[pid][1] += p[payload_off(p):]
    return pes


def cmd_thdcore(src, dst):
    pk = read(src)
    pmts = pmt_pids(pk)
    thd = ac3 = None
    for _, p in pk:
        if pid_of(p) in pmts and p[1] & 0x40:
            for st, pid, _ in pmt_entries(pmt_section(p)[1])[1]:
                thd = pid if st == 0x83 and thd is None else thd
                ac3 = pid if st == 0x81 and ac3 is None else ac3
            break
    assert thd is not None and ac3 is not None, (thd, ac3)
    starts = {i: (pid, bytes(b)) for pid, lst in collect_pes(pk, [thd, ac3]).items() for i, b in lst}
    out, cc = [], 0
    for i, (pre, p) in enumerate(pk):
        pid = pid_of(p)
        if pid in (thd, ac3):
            if i in starts:
                spid, buf = starts[i]
                pts, dts, es = parse_pes(buf)
                ext = 0x72 if spid == thd else 0x76
                opt = enc33(pts, 2) + bytes([0x01, 0x81, ext])
                hdr = bytes([0x80, 0x81, len(opt)]) + opt
                pes = b"\x00\x00\x01\xfd" + (len(hdr) + len(es)).to_bytes(2, "big") + hdr + es
                new, cc = packetise(thd, pes, cc)
                out.extend((pre, q) for q in new)
            continue
        if pid in pmts and p[1] & 0x40:
            o, sec = pmt_section(p)
            head, ents = pmt_entries(sec)
            new = bytearray(head + b"".join(e for st, epid, e in ents if epid != ac3))
            nl = len(new) + 4 - 3
            new[1] = (new[1] & 0xF0) | (nl >> 8)
            new[2] = nl & 0xFF
            new += crc32_mpeg(new).to_bytes(4, "big")
            p[o:] = new + b"\xff" * (188 - o - len(new))
        out.append((pre, p))
    write(dst, out)


def cmd_regroup(mode, arg, src, dst):
    pk = read(src)
    vpid = None
    for _, p in pk:
        if pid_of(p) in pmt_pids(pk) and p[1] & 0x40:
            vpid = next(pid for st, pid, _ in pmt_entries(pmt_section(p)[1])[1] if st in (0x1B, 0x24))
            break
    aus = [parse_pes(b) for _, b in collect_pes(pk, [vpid])[vpid]]
    es, starts = bytearray(), []
    for _, _, data in aus:
        starts.append(len(es))
        es += data
    if mode == "merge":
        bounds = starts[::arg]
    else:
        bounds = [0] + [s + arg for s in starts[1:] if s + arg < len(es)]
    bounds.append(len(es))
    out_v, cc, ai = [], 0, 0
    for b0, b1 in zip(bounds, bounds[1:]):
        while ai < len(starts) and starts[ai] < b0:
            ai += 1
        pts, dts = (aus[ai][0], aus[ai][1]) if ai < len(starts) and starts[ai] < b1 else (None, None)
        hdr = b"\x00\x00\x01\xe0\x00\x00\x80"
        if pts is None:
            hdr += b"\x00\x00"
        elif pts == dts:
            hdr += b"\x80\x05" + enc33(pts, 2)
        else:
            hdr += b"\xc0\x0a" + enc33(pts, 3) + enc33(dts, 1)
        new, cc = packetise(vpid, hdr + bytes(es[b0:b1]), cc)
        out_v.extend(new)
    out, vi = [], 0
    for pre, p in pk:
        if pid_of(p) == vpid:
            if vi < len(out_v):
                out.append((pre, out_v[vi]))
                vi += 1
        else:
            out.append((pre, p))
    out.extend((b"", q) for q in out_v[vi:])
    write(dst, out)


if __name__ == "__main__":
    if sys.argv[1] == "thdcore":
        cmd_thdcore(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "regroup":
        cmd_regroup(sys.argv[2], int(sys.argv[3]), sys.argv[4], sys.argv[5])
    else:
        raise SystemExit(__doc__)
