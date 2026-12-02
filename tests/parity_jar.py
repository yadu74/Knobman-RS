#!/usr/bin/env python3
"""True parity harness: compare KnobMan-RS frame 0 against the ORIGINAL JAR
executed headlessly (tests/Probe.java), not against possibly-stale thumbnails.

Usage: python3 tests/parity_jar.py [samples-dir] [jar] [knobman-bin]
"""
import glob
import os
import re
import struct
import subprocess
import sys
import tempfile
import zlib

SAMPLES = sys.argv[1] if len(sys.argv) > 1 else "../JKnobMan132-jar/Samples"
JAR = sys.argv[2] if len(sys.argv) > 2 else "../JKnobMan132-jar/JKnobMan.jar"
BIN = sys.argv[3] if len(sys.argv) > 3 else "./target/release/knobman"
HERE = os.path.dirname(os.path.abspath(__file__))


def px(data):
    pos = 8
    idat = b""
    w = h = ct = None
    plte = trns = None
    while pos < len(data):
        ln = struct.unpack(">I", data[pos:pos + 4])[0]
        t = data[pos + 4:pos + 8]
        if t == b"IHDR":
            w, h, bd, ct = struct.unpack(">IIBB", data[pos + 8:pos + 18])
        elif t == b"IDAT":
            idat += data[pos + 8:pos + 8 + ln]
        elif t == b"PLTE":
            plte = data[pos + 8:pos + 8 + ln]
        elif t == b"tRNS":
            trns = data[pos + 8:pos + 8 + ln]
        pos += 12 + ln
    raw = zlib.decompress(idat)
    ch = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ct]
    stride = w * ch
    out = bytearray()
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        f = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        for x in range(stride):
            a = line[x - ch] if x >= ch else 0
            b = prev[x]
            c = prev[x - ch] if x >= ch else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                pp = a + b - c
                pa, pb, pc = abs(pp - a), abs(pp - b), abs(pp - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        out += line
        prev = line
    if ct == 3:
        rgba = bytearray()
        for idx in out:
            rgba += plte[idx * 3:idx * 3 + 3]
            rgba.append(trns[idx] if trns and idx < len(trns) else 255)
        return w, h, 4, bytes(rgba)
    return w, h, ch, bytes(out)


def ini_of(raw):
    if raw[:2] == b"KM":
        ln = struct.unpack("<I", raw[2:6])[0]
        return raw[ln:].decode("utf-16-le", "replace")
    pos = 8
    while pos < len(raw):
        l = struct.unpack(">I", raw[pos:pos + 4])[0]
        t = raw[pos + 4:pos + 8]
        if t == b"tEXt":
            return raw[pos + 8:pos + 8 + l].split(b"\0", 1)[1].decode("utf-8", "replace")
        pos += 12 + l
    return ""


def main():
    tmp = tempfile.mkdtemp(prefix="knobparity")
    rows = []
    for src in sorted(glob.glob(os.path.join(SAMPLES, "*.knob"))):
        name = os.path.basename(src)[:-5]
        ini = ini_of(open(src, "rb").read())
        m = re.search(r"PreviewFrames=(\d+)", ini)
        total = (int(m.group(1)) if m else 5) - 1
        jo = os.path.join(tmp, name + "_java.png")
        ro = os.path.join(tmp, name + "_rust.png")
        rj = subprocess.run(["java", os.path.join(HERE, "Probe.java"), JAR, "frame", src, jo, str(total)],
                            capture_output=True, text=True)
        rr = subprocess.run([BIN, src, "--probe-frame", ro], capture_output=True, text=True)
        if rj.returncode != 0:
            rows.append((name, None, "java: " + rj.stderr.strip().splitlines()[-1][:60]))
            continue
        if rr.returncode != 0:
            rows.append((name, None, "rust: " + rr.stderr.strip().splitlines()[-1][:60]))
            continue
        w1, h1, c1, p1 = px(open(jo, "rb").read())
        w2, h2, c2, p2 = px(open(ro, "rb").read())
        if (w1, h1) != (w2, h2):
            rows.append((name, None, f"size {w1}x{h1} vs {w2}x{h2}"))
            continue
        tot = n = big = 0
        for i in range(0, len(p1), c1):
            j = i // c1 * c2
            for k in range(min(c1, c2)):
                d = abs(p1[i + k] - p2[j + k])
                tot += d
                n += 1
                if d > 8:
                    big += 1
        rows.append((name, tot / n, big))
    ok = [r for r in rows if r[1] is not None and r[1] < 1.0]
    near = [r for r in rows if r[1] is not None and 1.0 <= r[1] < 6]
    bad = [r for r in rows if r[1] is not None and r[1] >= 6]
    other = [r for r in rows if r[1] is None]
    print(f"EXACT (<1/255): {len(ok)}   NEAR (<6): {len(near)}   DIFF: {len(bad)}   ERR: {len(other)}")
    for name, d, big in sorted(bad, key=lambda r: -r[1]):
        print(f"   {name:20s} {d:7.2f}  ch>8: {big}")
    for name, d, big in sorted(near, key=lambda r: -r[1]):
        print(f"   near {name:16s} {d:7.2f}  ch>8: {big}")
    for name, _, msg in other:
        print(f"   ERR {name:17s} {msg}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
