#!/usr/bin/env python3
"""Pixel-parity test: render every sample with knobman-cli (frame 0) and compare
against the thumbnail embedded in the original .knob file (premultiplied RGBA).

Usage: python3 tests/parity.py [path-to-samples] [path-to-knobman-binary]
"""
import glob
import os
import struct
import subprocess
import sys
import tempfile
import zlib

SAMPLES = sys.argv[1] if len(sys.argv) > 1 else "../JKnobMan132-jar/Samples"
BIN = sys.argv[2] if len(sys.argv) > 2 else "./target/release/knobman"


def png_pixels(data):
    pos = 8
    idat = b""
    w = h = ct = None
    plte = trns = None
    while pos < len(data):
        ln = struct.unpack(">I", data[pos:pos + 4])[0]
        typ = data[pos + 4:pos + 8]
        if typ == b"IHDR":
            w, h, bd, ct = struct.unpack(">IIBB", data[pos + 8:pos + 18])
        elif typ == b"IDAT":
            idat += data[pos + 8:pos + 8 + ln]
        elif typ == b"PLTE":
            plte = data[pos + 8:pos + 8 + ln]
        elif typ == b"tRNS":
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


def thumb(data):
    if data[:2] == b"KM":
        ln = struct.unpack("<I", data[2:6])[0]
        return b"\x89PNG\r\n\x1a\n" + data[8:ln]
    return data


def main():
    tmp = tempfile.mkdtemp(prefix="knobparity")
    rows = []
    for src in sorted(glob.glob(os.path.join(SAMPLES, "*.knob"))):
        name = os.path.basename(src)[:-5]
        out = os.path.join(tmp, name + ".png")
        raw = open(src, "rb").read()
        # Java thumbnails are frame 0 of the *preview* strip: use PreviewFrames
        ini = None
        if raw[:2] == b"KM":
            ln = struct.unpack("<I", raw[2:6])[0]
            ini = raw[ln:].decode("utf-16-le", "replace")
        else:
            pos = 8
            while pos < len(raw):
                l = struct.unpack(">I", raw[pos:pos + 4])[0]
                t = raw[pos + 4:pos + 8]
                if t == b"tEXt":
                    ini = raw[pos + 8:pos + 8 + l].split(b"\0", 1)[1].decode("utf-8", "replace")
                    break
                pos += 12 + l
        import re
        m = re.search(r"PreviewFrames=(\d+)", ini or "")
        nframes = int(m.group(1)) if m else 5
        horz = bool(re.search(r"AlignHorizontal=1", ini or ""))
        r = subprocess.run([BIN, src, out, "--frames", str(nframes)], capture_output=True)
        if r.returncode != 0:
            rows.append((name, None, "render failed"))
            continue
        try:
            w1, h1, c1, p1 = png_pixels(thumb(raw))
            w2, h2, c2, p2 = png_pixels(open(out, "rb").read())
        except Exception as e:
            rows.append((name, None, f"decode: {e}"))
            continue
        # extract frame 0 cell from my strip
        if horz:
            fw, fh = w2 // nframes, h2
            dx, dy = 0, 0
        else:
            fw, fh = w2, h2 // nframes
            dx, dy = 0, 0
        if (w1, h1) != (fw, fh):
            rows.append((name, None, f"size {w1}x{h1} vs {fw}x{fh} (stale thumbnail?)"))
            continue
        tot = n = big = 0
        for y in range(fh):
            for x in range(fw):
                i = (y * w1 + x) * c1
                j = ((y + dy) * w2 + (x + dx)) * c2
                a1 = p1[i + 3] if c1 == 4 else 255
                a2 = p2[j + 3]
                for k in range(3):
                    d = abs(p1[i + k] * a1 // 255 - p2[j + k] * a2 // 255)
                    tot += d
                    n += 1
                    if d > 32:
                        big += 1
        rows.append((name, tot / n, big))
    ok = [r for r in rows if r[1] is not None and r[1] < 6]
    bad = [r for r in rows if r[1] is not None and r[1] >= 6]
    other = [r for r in rows if r[1] is None]
    print(f"PASS (<6/255 mean premultiplied diff): {len(ok)}")
    print(f"HIGHER DIFF: {len(bad)}")
    for name, d, big in sorted(bad, key=lambda r: -r[1]):
        print(f"   {name:20s} {d:7.2f}  pixels>32: {big}")
    print(f"OTHER: {len(other)}")
    for name, _, msg in other:
        print(f"   {name:20s} {msg}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
