#!/usr/bin/env python3
"""ur824_probe.py - command-line probe for the Steinberg UR824 DSP mixer.

The UR824 exposes a vendor-specific USB-MIDI interface (no physical MIDI
jacks). The DSP mixer ("dspMixFx") is controlled through Yamaha-style SysEx
messages on that port. On Linux the port appears as an ALSA rawmidi device,
e.g. ``hw:1,0,0`` / ``/dev/snd/midiC1D0``. See ../docs/PROTOCOL.md.

Only the Python standard library is required.

Sub-commands
------------
    info                         firmware versions
    get PARAM [CH ...]           read a parameter (default channel 0)
    set PARAM CH VALUE --yes     write a parameter (LIVE - affects audio!)
    dump-params [-o FILE]        read every parameter of every channel to JSON
    meters [--rate 0] [--once]   show live level meters in dBFS
    bulk [-o FILE.syx] [--json]  request the full bulk dump ("F_All")
    decode-bulk FILE.syx         decode a saved bulk dump offline (no device)

WARNING: ``set`` changes the live mixer immediately (there is no undo).
Read the old value first and restore it afterwards.
"""

import argparse
import glob
import json
import os
import re
import select
import sys
import threading
import time

# --------------------------------------------------------------------------
# Protocol constants
# --------------------------------------------------------------------------
YAMAHA = 0x43
GROUP_DIGITAL_MIXER = 0x3E
MODEL_UR = 0x14            # model id answered by the UR824 (same as UR44C)

KEEPALIVE = bytes.fromhex("F0 43 10 3E 14 00 04 02 F7")
FW_REQUEST = bytes.fromhex("F0 43 30 3E 14 00 70 02 F7")
BULK_REQUEST_ALL = bytes.fromhex("F0 43 20 3E 14 01 01 00 00 00 00 03 F7")
PARAM_PREFIX_CHANGE = bytes.fromhex("F0 43 10 3E 14 01 01 00")
PARAM_PREFIX_REQUEST = bytes.fromhex("F0 43 30 3E 14 01 01 00")
METER_PREFIX = bytes.fromhex("F0 43 10 3E 14 02 02")

# Meter calibration (measured with a 1 kHz sine, -3 .. -60 dBFS):
#   value = 7804 + 102.4 * dBFS   (0 means "no signal")
METER_ZERO_DBFS = 7804.0
METER_PER_DB = 102.4

# Number of channels ("channel" byte range) per parameter group, see
# PARAMETERS.md. Group numbers come from memapi_ur824.dll.
GROUP_CHANNELS = {0: 1, 1: 28, 2: 8, 3: 1, 4: 4, 5: 72, 6: 8}

CHANNEL_NAMES = (
    [f"Analog {i}" for i in range(1, 9)]
    + [f"Optical A {i}" for i in range(1, 9)]
    + ["S/PDIF A L", "S/PDIF A R"]
    + [f"Optical B {i}" for i in range(1, 9)]
    + ["S/PDIF B L", "S/PDIF B R"]
)  # inferred layout of the 28 mixer input channels


# --------------------------------------------------------------------------
# Encoding helpers
# --------------------------------------------------------------------------
def encode_value(v):
    """32-bit two's complement value -> 5 x 7-bit bytes, MSB first."""
    v &= 0xFFFFFFFF
    return [(v >> s) & 0x7F for s in (28, 21, 14, 7, 0)]


def decode_value(b):
    """5 x 7-bit bytes, MSB first -> signed 32-bit int."""
    v = 0
    for x in b:
        v = (v << 7) | (x & 0x7F)
    v &= 0xFFFFFFFF
    return v - (1 << 32) if v & 0x80000000 else v


def param_change(pid, ch, value):
    return PARAM_PREFIX_CHANGE + bytes([(pid >> 7) & 0x7F, pid & 0x7F, 0, 0, ch & 0x7F] + encode_value(value) + [0xF7])


def param_request(pid, ch):
    return PARAM_PREFIX_REQUEST + bytes([(pid >> 7) & 0x7F, pid & 0x7F, 0, 0, ch & 0x7F, 0xF7])


def meter_request(rate=None):
    """rate=None -> 5 Hz; 0x00..0x08 -> 20 Hz; 0x7F -> 10 Hz (observed)."""
    body = [0xF0, 0x43, 0x30, 0x3E, 0x14, 0x02, 0x02]
    if rate is not None:
        body.append(rate & 0x7F)
    return bytes(body + [0xF7])


def decode_meter_frame(msg):
    """Return the 104 21-bit meter slots of a meter frame."""
    d = msg[len(METER_PREFIX):-1]
    return [(d[3 * i] << 14) | (d[3 * i + 1] << 7) | d[3 * i + 2] for i in range(len(d) // 3)]


def meter_to_dbfs(v):
    if v <= 0 or v & 0x8000:      # 0 = silence, 0x9FFF = inactive slot
        return None
    return (v - METER_ZERO_DBFS) / METER_PER_DB


# Fader / send / master level, 0..127 (103 = 0 dB). From memapi_ur824.dll.
def fader_db(v):
    if v <= 0:
        return float("-inf")
    if v <= 13:
        return -74.0 + (v - 1) * 2.0
    if v <= 43:
        return -49.0 + (v - 14) * 1.0
    if v <= 63:
        return -19.5 + (v - 44) * 0.5
    return -9.75 + (v - 64) * 0.25


# --------------------------------------------------------------------------
# Bulk dump decoding (works offline)
# --------------------------------------------------------------------------
def unpack_7to8(data):
    """Yamaha packing: 7 data bytes followed by one byte holding their MSBs
    (bit 6 belongs to the first of the 7 bytes)."""
    out = bytearray()
    for g in range(0, len(data), 8):
        grp = data[g:g + 8]
        if len(grp) < 8:
            out += grp
            break
        msb = grp[7]
        for i, b in enumerate(grp[:7]):
            out.append(b | (0x80 if (msb >> (6 - i)) & 1 else 0))
    return bytes(out)


def decode_bulk(msg):
    """Decode an 'F_All' bulk dump message into {param_id: [values per channel]}.

    Message: F0 43 0n 3E <count:2x7bit> 14 <address:7> <packed data> <checksum> F7
      count    = number of bytes from the address up to the last data byte
      checksum = (-sum(address .. last data byte)) & 0x7F
    Unpacked data:
      [0:16]   block name ("F_All")         [28:32] u32 BE directory length
      directory: sections '80 01 <u16 count>' followed by entries
                 '<u16 id> <u8 type> <u8 size>' (+ '<u16 elements>' if type & 0x40)
      [32-byte header "D_All", u32 BE data length at +28]
      values: per section, per entry, `count` values of size*elements bytes,
              big endian; type 0x00 = signed, 0x01 = unsigned, 0x40 = array/string
    """
    if msg[:4] != bytes([0xF0, 0x43, msg[2], 0x3E]) or msg[2] & 0xF0 != 0x00:
        raise ValueError("not a Yamaha bulk dump")
    count = (msg[4] << 7) | msg[5]
    if msg[6] != MODEL_UR:
        raise ValueError("unexpected model id")
    body = msg[7:-2]
    if len(body) != count:
        raise ValueError(f"count mismatch: header {count}, actual {len(body)}")
    if (-sum(body)) & 0x7F != msg[-2]:
        raise ValueError("checksum mismatch")
    address, packed = body[:7], body[7:]
    u = unpack_7to8(packed)
    name = u[0:16].rstrip(b"\0").decode("latin-1")
    dir_len = int.from_bytes(u[28:32], "big")
    i, sections = 32, []
    while i < 32 + dir_len:
        if u[i] == 0x80:
            sections.append(dict(count=int.from_bytes(u[i + 2:i + 4], "big"), entries=[]))
            i += 4
            continue
        pid = int.from_bytes(u[i:i + 2], "big")
        typ, size = u[i + 2], u[i + 3]
        i += 4
        elements = None
        if typ & 0x40:
            elements = int.from_bytes(u[i:i + 2], "big")
            i += 2
        sections[-1]["entries"].append((pid, typ, size, elements))
    data_hdr = u[i:i + 32]
    data_name = data_hdr[0:16].rstrip(b"\0").decode("latin-1")
    data_len = int.from_bytes(data_hdr[28:32], "big")
    v = i + 32
    values = {}
    for sec in sections:
        for pid, typ, size, elements in sec["entries"]:
            n = size * (elements or 1)
            vals = []
            for _ in range(sec["count"]):
                raw = u[v:v + n]
                v += n
                if elements:
                    vals.append(raw.rstrip(b"\0").decode("latin-1"))
                else:
                    vals.append(int.from_bytes(raw, "big", signed=(typ == 0x00)))
            values[pid] = vals
    return dict(address=address.hex(" "), name=name, data_name=data_name,
                data_length=data_len, sections=sections, values=values)


# --------------------------------------------------------------------------
# Device access
# --------------------------------------------------------------------------
def find_rawmidi():
    """Locate /dev/snd/midiC<card>D0 of the UR824 via /proc/asound/cards."""
    try:
        cards = open("/proc/asound/cards").read()
    except OSError:
        cards = ""
    for m in re.finditer(r"^\s*(\d+)\s+\[([^\]]+)\]:.*$\n(.*)$", cards, re.M):
        if "UR824" in m.group(0):
            path = f"/dev/snd/midiC{m.group(1)}D0"
            if os.path.exists(path):
                return path
    cands = glob.glob("/dev/snd/midiC*D0")
    raise SystemExit(f"UR824 not found in /proc/asound/cards (rawmidi devices: {cands})")


class UR824:
    def __init__(self, path=None):
        self.path = path or find_rawmidi()
        self.fd = os.open(self.path, os.O_RDWR | os.O_NONBLOCK)
        self.params = {}
        self.meter = None
        self.meter_count = 0
        self.other = []
        self.cond = threading.Condition()
        threading.Thread(target=self._reader, daemon=True).start()

    def write(self, msg):
        os.write(self.fd, msg)

    def _reader(self):
        cur = None
        while True:
            r, _, _ = select.select([self.fd], [], [], 0.1)
            if not r:
                continue
            try:
                data = os.read(self.fd, 65536)
            except BlockingIOError:
                continue
            for b in data:
                if b == 0xF0:
                    cur = bytearray([b])
                elif cur is not None:
                    cur.append(b)
                    if b == 0xF7:
                        self._dispatch(bytes(cur))
                        cur = None

    def _dispatch(self, m):
        with self.cond:
            if m.startswith(METER_PREFIX):
                self.meter = decode_meter_frame(m)
                self.meter_count += 1
            elif len(m) == 19 and m.startswith(PARAM_PREFIX_CHANGE):
                self.params[((m[8] << 7) | m[9], m[12])] = decode_value(m[13:18])
            else:
                self.other.append(m)
            self.cond.notify_all()

    def _wait(self, pred, timeout):
        end = time.time() + timeout
        with self.cond:
            while not pred():
                left = end - time.time()
                if left <= 0:
                    return False
                self.cond.wait(left)
        return True

    def get(self, pid, ch=0, timeout=0.5, retries=2):
        for _ in range(retries + 1):
            with self.cond:
                self.params.pop((pid, ch), None)
            self.write(param_request(pid, ch))
            if self._wait(lambda: (pid, ch) in self.params, timeout):
                return self.params[(pid, ch)]
        return None

    def set(self, pid, ch, value):
        self.write(param_change(pid, ch, value))

    def firmware(self, timeout=1.0):
        self.other.clear()
        self.write(FW_REQUEST)
        pfx = bytes.fromhex("F0 43 10 3E 14 00 70 02")
        if not self._wait(lambda: any(m.startswith(pfx) for m in self.other), timeout):
            return None
        m = next(m for m in self.other if m.startswith(pfx))
        payload = m[9:-1]                       # 3 records of 8-byte name + 8-byte version
        out = {}
        for k in range(0, len(payload) - 15, 16):
            name = payload[k:k + 8].rstrip(b"\0").decode("latin-1")
            ver = payload[k + 8:k + 16].rstrip(b"\0 ").decode("latin-1")
            out[name] = ver
        return out

    def bulk(self, timeout=3.0):
        self.other.clear()
        self.write(BULK_REQUEST_ALL)
        ok = self._wait(lambda: any(m[:4] == bytes([0xF0, 0x43, 0x00, 0x3E]) for m in self.other), timeout)
        if not ok:
            return None
        return next(m for m in self.other if m[:4] == bytes([0xF0, 0x43, 0x00, 0x3E]))


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------
def load_table():
    here = os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(here, "param_table.json")
    try:
        return {r["id"]: r for r in json.load(open(path))}
    except OSError:
        return {}


def cmd_info(dev, args):
    print("device:", dev.path)
    fw = dev.firmware()
    print("firmware:", fw if fw else "no reply")


def cmd_get(dev, args):
    table = load_table()
    chans = args.ch or [0]
    name = table.get(args.param, {}).get("name", "?")
    for ch in chans:
        print(f"param {args.param} ({name}) ch {ch}: {dev.get(args.param, ch)}")


def cmd_set(dev, args):
    if not args.yes:
        raise SystemExit("refusing to write without --yes (writes are live and have no undo)")
    old = dev.get(args.param, args.ch)
    dev.set(args.param, args.ch, args.value)
    time.sleep(0.05)
    print(f"param {args.param} ch {args.ch}: {old} -> {dev.get(args.param, args.ch)}")


def cmd_dump_params(dev, args):
    table = load_table()
    if not table:
        raise SystemExit("param_table.json missing - run extract_param_table.py first")
    out = {}
    for pid, rec in sorted(table.items()):
        n = GROUP_CHANNELS.get(rec["group"], 1)
        vals = [dev.get(pid, ch) for ch in range(n)]
        out[pid] = dict(name=rec["name"], values=vals)
        print(f"{pid:4d} {rec['name']:24s} {vals if n > 1 else vals[0]}", file=sys.stderr)
    data = json.dumps(out, indent=1)
    if args.output:
        open(args.output, "w").write(data)
    else:
        print(data)


def cmd_meters(dev, args):
    rate = None if args.rate < 0 else args.rate

    def keep():
        while True:
            dev.write(KEEPALIVE)
            dev.write(meter_request(rate))
            time.sleep(1.0)

    threading.Thread(target=keep, daemon=True).start()

    def fmt(v):
        db = meter_to_dbfs(v)
        return "  -inf" if db is None else f"{db:6.1f}"

    try:
        while True:
            c = dev.meter_count
            dev._wait(lambda: dev.meter_count > c, 2.0)
            m = dev.meter
            if m is None:
                print("no meter data (is the keepalive answered?)")
                continue
            ins = " ".join(fmt(m[2 * ch]) for ch in range(28))
            daw = f"DAW {fmt(m[56])} {fmt(m[58])}"
            mst = f"MST {fmt(m[60])} {fmt(m[62])}"
            print(f"{ins} | {daw} | {mst}")
            if args.once:
                break
    finally:
        dev.write(meter_request(None))   # fall back to the slow 5 Hz mode


def cmd_bulk(dev, args):
    msg = dev.bulk()
    if msg is None:
        raise SystemExit("no bulk dump received")
    if args.output:
        open(args.output, "wb").write(msg)
        print(f"wrote {len(msg)} bytes to {args.output}")
    if args.json:
        print(json.dumps(decode_bulk(msg)["values"], indent=1))


def cmd_decode_bulk(args):
    msg = open(args.file, "rb").read()
    res = decode_bulk(msg)
    table = load_table()
    print(f"# block '{res['name']}' / '{res['data_name']}', address {res['address']}, "
          f"data length {res['data_length']}", file=sys.stderr)
    out = {pid: dict(name=table.get(pid, {}).get("name"), values=v) for pid, v in res["values"].items()}
    print(json.dumps(out, indent=1))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--device", help="rawmidi device node, default: auto-detect (/dev/snd/midiC<N>D0)")
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info")
    p = sub.add_parser("get")
    p.add_argument("param", type=int)
    p.add_argument("ch", type=int, nargs="*")
    p = sub.add_parser("set")
    p.add_argument("param", type=int)
    p.add_argument("ch", type=int)
    p.add_argument("value", type=int)
    p.add_argument("--yes", action="store_true", help="confirm a live write")
    p = sub.add_parser("dump-params")
    p.add_argument("-o", "--output")
    p = sub.add_parser("meters")
    p.add_argument("--rate", type=lambda s: int(s, 0), default=0,
                   help="meter stream argument: -1 = none (5 Hz), 0..8 = 20 Hz, 0x7F = 10 Hz")
    p.add_argument("--once", action="store_true")
    p = sub.add_parser("bulk")
    p.add_argument("-o", "--output")
    p.add_argument("--json", action="store_true")
    p = sub.add_parser("decode-bulk")
    p.add_argument("file")
    args = ap.parse_args()

    if args.cmd == "decode-bulk":
        return cmd_decode_bulk(args)
    dev = UR824(args.device)
    {"info": cmd_info, "get": cmd_get, "set": cmd_set, "dump-params": cmd_dump_params,
     "meters": cmd_meters, "bulk": cmd_bulk}[args.cmd](dev, args)


if __name__ == "__main__":
    main()
