#!/usr/bin/env python3
"""Extract the UR824 DSP parameter table from Steinberg's memapi_ur824.dll.

This is a purely *offline* tool. It never talks to the device.

Background
----------
The Windows "TOOLS for UR824" package ships ``memapi_ur824.dll`` (32-bit PE),
the library dspMixFx uses to talk to the DSP mixer. It contains a static table
with one 44-byte record per DSP parameter. Relative to the record's
name pointer ``N`` (the offset at which a pointer to the parameter name
string is stored) the layout is::

    N-40  u16 id   | u16 0xFFFF     parameter id as used on the wire (exact)
    N-36  u32 flags                 0x101 = unsigned, 0x001 = signed (pan/bal),
                                    0x102 = unsigned, value wider than 7 bits
    N-32  u32 group                 0 = global, 1 = input channel (x28),
                                    2 = channel strip (x8), 3 = guitar amp (x1),
                                    4 = head amp (x4), 5 = morph library (x72),
                                    6 = morph system (x8)
    N-28  i32 x                     unknown (-1, 0, 2, 6 seen)
    N-24  u32 k                     always 0x38 (56)
    N-20  u32 mask                  update/category bit mask
    N-16  i32 max
    N-12  i32 min
    N-8   i32 default
    N-4   u32 pointer to the live value (in .data)
    N+0   u32 pointer to the name string

The DLL also contains arrays of pointers to display strings ("-INF",
"-74.00", ... "6.00"); these give the exact value-to-text laws used by
dspMixFx. This tool locates them by searching for runs of string pointers.

Usage
-----
    extract_param_table.py memapi_ur824.dll [--json out.json] [--markdown out.md]
                                            [--strings out.json]

How to obtain the DLL
---------------------
    TOOLS_for_UR824_V220_Win.zip  (download.steinberg.net)
      -> setup.exe (Inno Setup)   : innoextract -I "tmp/URApComm.cab" setup.exe
      -> URApComm.cab             : cabextract URApComm.cab
      -> memapi_ur824.dll         (32-bit; memapi_ur824.dll1 is the 64-bit build)
"""

import argparse
import json
import re
import struct
import sys

GROUPS = {0: "global", 1: "input channel (28)", 2: "channel strip (8)", 3: "guitar amp (1)",
          4: "head amp (4)", 5: "morph library (72)", 6: "morph system (8)"}


class PE32:
    """Just enough of a PE32 parser to map file offsets <-> virtual addresses."""

    def __init__(self, data: bytes):
        self.data = data
        pe = struct.unpack_from("<I", data, 0x3C)[0]
        if data[pe:pe + 4] != b"PE\0\0":
            raise ValueError("not a PE file")
        nsec = struct.unpack_from("<H", data, pe + 6)[0]
        optsz = struct.unpack_from("<H", data, pe + 20)[0]
        magic = struct.unpack_from("<H", data, pe + 24)[0]
        if magic != 0x10B:
            raise ValueError("only the 32-bit DLL (PE32) is supported")
        self.imagebase = struct.unpack_from("<I", data, pe + 24 + 28)[0]
        self.sections = []
        so = pe + 24 + optsz
        for i in range(nsec):
            name, vsz, va, rawsz, rawptr = struct.unpack_from("<8sIIII", data, so + i * 40)
            self.sections.append((name.rstrip(b"\0").decode(), va, vsz, rawptr, rawsz))

    def off2va(self, off):
        for _, va, _, rp, rs in self.sections:
            if rp <= off < rp + rs:
                return self.imagebase + va + (off - rp)
        return None

    def va2off(self, v):
        for _, va, _, rp, rs in self.sections:
            if self.imagebase + va <= v < self.imagebase + va + rs:
                return rp + (v - self.imagebase - va)
        return None

    def cstr(self, v):
        off = self.va2off(v)
        if off is None:
            return None
        end = self.data.find(b"\0", off)
        if end < 0 or end - off > 64:
            return None
        try:
            return self.data[off:end].decode("latin-1")
        except UnicodeDecodeError:
            return None

    def i32(self, off):
        return struct.unpack_from("<i", self.data, off)[0]

    def u32(self, off):
        return struct.unpack_from("<I", self.data, off)[0]


IDENT_RE = re.compile(r"^[A-Z][A-Za-z0-9]{3,40}$")


def extract_params(pe: PE32):
    """Return the parameter records, sorted by id.

    Records are found structurally: a u32 whose high half is 0xFFFF (the id
    word), followed 16 bytes later by the constant 0x38, and 40 bytes later by
    a pointer to an identifier-like string (the parameter name).
    """
    records = []
    data = pe.data
    for s in range(0, len(data) - 44, 4):
        idword = pe.u32(s)
        if idword >> 16 != 0xFFFF or pe.u32(s + 16) != 0x38:
            continue
        name = pe.cstr(pe.u32(s + 40))
        if not name or not IDENT_RE.match(name):
            continue
        n = s + 40
        records.append(dict(
            id=idword & 0xFFFF,
            name=name,
            flags=pe.u32(n - 36),
            group=pe.i32(n - 32),
            x=pe.i32(n - 28),
            k=pe.u32(n - 24),
            mask=pe.u32(n - 20),
            max=pe.i32(n - 16),
            min=pe.i32(n - 12),
            default=pe.i32(n - 8),
            table_offset=n - 40,
        ))
    records.sort(key=lambda r: r["id"])
    return records


def extract_string_tables(pe: PE32, min_len=4):
    """Find runs of consecutive pointers to short strings (display tables)."""
    tables = []
    run = []
    data = pe.data
    for off in range(0, len(data) - 4, 4):
        s = pe.cstr(pe.u32(off))
        if s is not None and 0 < len(s) < 24 and all(32 <= ord(c) < 127 for c in s):
            run.append((off, s))
            continue
        if len(run) >= min_len:
            tables.append(dict(offset=run[0][0], strings=[x for _, x in run]))
        run = []
    return tables


def find_table(tables, first, second):
    """Return the strings of the run that contains `first` immediately followed by `second`."""
    for t in tables:
        s = t["strings"]
        for i in range(len(s) - 1):
            if s[i] == first and s[i + 1] == second:
                return t["offset"] + 4 * i, s[i:]
    return None, None


def named_laws(tables):
    """Pick out the value->text laws we care about."""
    out = {}
    off, s = find_table(tables, "-INF", "-74.00")
    if s:
        out["fader_0_127"] = dict(offset=off, values=s[:128])
    off, s = find_table(tables, "-INF", "-96.00")
    if s:
        out["line_out_level_0_127"] = dict(offset=off, values=s[:128])
    off, s = find_table(tables, "Out", "MIX 1 L/R")
    if s:
        out["patch_lists_raw"] = dict(offset=off + 4, values=s[1:60])
    off, s = find_table(tables, "L16", "L15")
    if s:
        out["pan"] = dict(offset=off, values=s[:33])
    off, s = find_table(tables, "A:ADAT B:ADAT", "A:ADAT B:S/PDIF")
    if s:
        out["digital_mode_and_following"] = dict(offset=off, values=s[:30])
    return out


def markdown(records):
    lines = ["| id | name | scope | min | max | default | flags | mask |",
             "|---:|------|-------|----:|----:|--------:|------:|-----:|"]
    for r in records:
        lines.append(f"| {r['id']} | `{r['name']}` | {GROUPS.get(r['group'], r['group'])} | {r['min']} | "
                     f"{r['max']} | {r['default']} | {r['flags']:#x} | {r['mask']:#x} |")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dll", help="path to memapi_ur824.dll (32-bit)")
    ap.add_argument("--json", help="write parameter table as JSON")
    ap.add_argument("--markdown", help="write parameter table as Markdown")
    ap.add_argument("--strings", help="write display-string tables (value laws) as JSON")
    args = ap.parse_args()

    data = open(args.dll, "rb").read()
    pe = PE32(data)
    records = extract_params(pe)
    if args.json:
        json.dump(records, open(args.json, "w"), indent=1)
    if args.markdown:
        open(args.markdown, "w").write(markdown(records))
    if args.strings:
        tables = extract_string_tables(pe)
        json.dump(named_laws(tables), open(args.strings, "w"), indent=1)
    if not (args.json or args.markdown or args.strings):
        for r in records:
            print(f"{r['id']:4d} {r['name']:24s} [{r['min']:5d}..{r['max']:5d}] def={r['default']:5d} "
                  f"group={r['group']} flags={r['flags']:#x} mask={r['mask']:#x}")
    print(f"{len(records)} parameter records", file=sys.stderr)


if __name__ == "__main__":
    main()
