# Tools

Small Python 3 helpers (standard library only) for working with the UR824
DSP protocol. See [../docs/PROTOCOL.md](../docs/PROTOCOL.md).

| file | purpose |
|------|---------|
| `ur824_probe.py` | Command-line access to a connected UR824: firmware info, get/set parameters, dump all parameters, live meters in dBFS, request and decode the bulk dump. |
| `extract_param_table.py` | Offline: reads the parameter table and value-display tables out of `memapi_ur824.dll` from Steinberg's "TOOLS for UR824". |
| `param_table.json` | Output of `extract_param_table.py`: all 221 parameters (id, name, group, min, max, default, flags, mask). `ur824_probe.py` uses it for names and channel counts. |
| `display_tables.json` | Output of `extract_param_table.py --strings`: the dB/pan/routing label tables. |

## ur824_probe.py

```sh
./ur824_probe.py info                      # firmware versions
./ur824_probe.py get 48                    # Mix 1 master level
./ur824_probe.py get 16 0 1 2 3            # Mix 1 level of inputs 1..4
./ur824_probe.py set 68 0 1 --yes          # PHONES 1 <- Mix 2   (LIVE!)
./ur824_probe.py dump-params -o now.json   # every parameter of every channel
./ur824_probe.py meters                    # 20 Hz meters, Ctrl-C to stop
./ur824_probe.py bulk -o backup.syx        # full device dump (read-only request)
./ur824_probe.py decode-bulk backup.syx    # offline decode to JSON
```

The device is found automatically through `/proc/asound/cards`. Use
`--device /dev/snd/midiC<N>D0` to override this. Only one program can have
the rawmidi port open, so close the GUI before using the probe.

**`set` changes the live mixer immediately.** It refuses to run without
`--yes`, and prints the old and new value.

## extract_param_table.py

```sh
innoextract -I "tmp/URApComm.cab" TOOLS_for_UR824_V220_Win/setup.exe
cabextract tmp/URApComm.cab                      # -> memapi_ur824.dll
./extract_param_table.py memapi_ur824.dll --json param_table.json \
                         --markdown params.md --strings display_tables.json
```

Only the 32-bit DLL (`memapi_ur824.dll`) is supported. The script parses the
PE headers itself and needs no extra modules.

## Samples

`samples/` holds raw captures from the test unit (48 kHz, firmware V2.11).
They can be used as test vectors for decoders:

* `f_all_48k.syx`: a complete bulk dump reply (6800 bytes). Decode it with
  `./ur824_probe.py decode-bulk samples/f_all_48k.syx`.
* `meter_frame.syx`: one 320-byte meter frame. It was captured while music
  played on DAW 1/2 (slots 56..63) and with noise on analog input 3
  (slots 4/5).
