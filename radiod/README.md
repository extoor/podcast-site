**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

# radiod

> Since 0.6.0 radiod is a project of its own: [extoor/dab-radiod](https://github.com/extoor/dab-radiod). This
> folder is the copy of before; it is not developed any more.

A DAB+ receiver for the site: it takes the I/Q samples of one ensemble from an RTL-SDR dongle
behind `rtl_tcp` and gives every station of it as a live stream. Everything from the samples
to the AAC frames is this crate's own code (no SDR or DAB library): ETSI EN 300 401 (DAB) and
TS 102 563 (DAB+).

## What it does

```
rtl_tcp ──I/Q 2.048 MS/s──► OFDM (mode I) ──► FIC: ensemble, stations, subchannels
                                     │
                                     └──► MSC: subchannels of the stations listened to
                                          time de-interleaving, depuncturing, Viterbi
                                          ──► DAB+ superframes: fire code, RS(120,110), AU CRC
                                          ──► LOAS/LATM frames ──► listeners (HTTP)
```

- **OFDM**: the null symbol finds the frame, the phase reference symbol gives the timing
  (the peak of the channel's impulse response) and the frequency offset in whole carriers
  (±40 kHz), the guard intervals the fine offset; differential QPSK, frequency
  de-interleaving.
- **FIC**: depuncturing, Viterbi (K = 7), energy dispersal, CRC; FIGs 0/0, 0/1, 0/2, 1/0,
  1/1: the ensemble's name, the services and their labels, the subchannels and their
  protection.
- **MSC**: subchannels with equal error protection (profiles A and B).
- **DAB+**: superframes of five logical frames found by the fire code, Reed–Solomon corrected,
  cut into AAC access units, each checked by its CRC.
- **PAD** (0.5.0): what a station says beside its sound, from the data element its access units
  begin with: the dynamic label (in segments, EBU Latin, UCS-2 or UTF-8), the piece it names
  (DL Plus: title, artist, album), the pictures of the slideshow (MOT objects, JPEG or PNG up to
  512 KB, shown at their time). Every group has its CRC: what was lost comes with the station's
  next repeat.
- **Output**: LOAS/LATM, not ADTS: DAB+ uses 960-sample AAC frames, which an ADTS header
  cannot say. Every LOAS frame carries the AudioSpecificConfig (HE-AAC's SBR and PS signalled
  explicitly), so a listener can join at any frame. The site's engine (audiocore) plays it;
  FFmpeg 7.1 cannot decode SBR with 960-sample frames (it gives only the 24 kHz core).

## The service

```
radiod serve --rtl <rtl-host>:1234 --channel <channel> [--gain <dB>|auto] [options]
```

| Flag | Variable | Default | |
|---|---|---|---|
| `--rtl` | `RADIOD_RTL` | — | `host:port` of `rtl_tcp` |
| `--channel` | `RADIOD_CHANNEL` | — | a Band III channel, `5A` … `13F` |
| `--gain` | `RADIOD_GAIN` | `auto` | the tuner's gain, dB (`29.7`) or `auto` |
| `--ppm` | `RADIOD_PPM` | `0` | the crystal's correction (OFDM corrects up to ±40 kHz anyway) |
| `--listen` | `RADIOD_LISTEN` | `0.0.0.0:8090` | the stations |
| `--health` | `RADIOD_HEALTH` | `0.0.0.0:8091` | `GET /health` |
| `--linger` | `RADIOD_LINGER` | `30` | seconds the dongle is kept after the last listener left |
| `--rescan` | `RADIOD_RESCAN` | `6` | hours between refreshes of the station list while no one listens |
| `--max-listeners` | `RADIOD_MAX_LISTENERS` | `64` | listeners in all; more get 503 |
| `--log-level` | `RADIOD_LOG_LEVEL` | `info` | `debug`, `info`, `warn`, `error` |

A flag wins over its variable. `radiod --version` prints the version; the first log line has
it too. `radiod health [address:port]` checks `/health` (the image's health check: there is no
shell in it).

The image is `ghcr.io/<owner>/<repo>/radiod` (distroless, UID 65532, `docker/Dockerfile`, target
`radiod`; its own workflow, `radiod.yml`); in the cluster — its own chart `deploy/helm/radiod`, one for every site, see
[docs/deploy.md](../docs/deploy.md#dab-radio-radiod).

HTTP:

- `GET /stations` — JSON: the channel, the ensemble (id, label), its stations (id as hex,
  label, `dab_plus`, kbit/s, the audio's format once it was decoded, listeners) and the
  receiver (connected, synced, SNR, frequency offset, tuner, the last error);
- `GET /stations/<SId>.loas` — the station live (`audio/aac`, chunked): no length, no
  seeking. It starts with the last 2.4 s of the air when the station is being decoded already
  (0.3.0): the player starts at once and keeps them ahead. A listener that falls behind by
  more than ~4 s loses superframes, not the stream; a stream with no audio for 30 s ends;
- `GET /stations/<SId>.json` — how the station comes in now (0.4.0; the player's signal
  bars): `level` 0 to 5 (no sync — 0; by the SNR in steps of 3 dB from 5 dB to 17; at most 3
  when a Reed–Solomon codeword went uncorrected in the last 10 s, at most 1 when an audio
  frame was lost), `synced`, `synced_s` (since when), `snr_db`, `window_s` (10) and `errors`
  (`au` lost frames, `rs` uncorrected codewords over that window; `null` while the station is
  not being decoded). And what it says (0.5.0): `text` — `text`, one line, and where the station
  names them `title`, `artist`, `album`, `running`; `null` — nothing, or not decoded — and
  `picture`, its address beside this one, `<SId>/<hash>.png` or `.jpg`; `null` until one came whole
  (a station repeats it for up to a minute); the last one is kept an hour after the last listener;
- `GET /stations/<SId>/<hash>.png` — that picture; one gone by — 404;
- `GET /health` on its own address — 200 while the service runs (a missing dongle shows in
  `/stations`, it is no reason to restart).

It is meant for the site's application inside the cluster, not for visitors: there is no
authentication; a network policy decides who reaches it.

### Resources

The dongle is connected only while it is needed: a station has a listener, or the station list
is due (at the start, then every `--rescan` hours). A scan takes about a second; then, with no
listeners, the dongle is let go: an idle service takes no CPU, and `rtl_tcp` (one client at a
time) is free for other programs. While connected, the whole ensemble is demodulated and its
FIC read, but only the subchannels of the stations listened to are decoded. Measured on the
x86 development server, the dongle stand-in replaying a recording in real time: idle 0% CPU,
one station 14% of a core, three 21%; 7.5 MB of memory.

When `rtl_tcp` closes the connection or sends nothing for 5 s, the receiver connects again
while it is still needed: after 1 s, then twice as long each time up to 30 s (a session that
got as far as the dongle starts over at 1 s). A lost sync is logged once (with the timing
peak that lost it), then once a minute while there is none; the demodulator always takes the
next samples (0.4.1: before that, a sync lost right after a false start could keep it on the
same samples for good — a core busy, the dongle's bytes no longer read, `rtl_tcp` queuing
them until its memory ran out). When the receiver reads slower than `rtl_tcp` sends (below
97% over 10 s: the CPU cannot keep up, `rtl_tcp` queues the rest), the log says so once a
minute.

### Security

`rtl_tcp` has no authentication: keep it on the local network and let only this service's
node reach it (a network policy in the cluster, a firewall at the dongle's host).

## Which channel: a sweep

```
radiod sweep --rtl <host:port> [--gain <dB|auto>] [--ppm <n>] [--channels 5A,11D,…]
```

Tunes the 41 channels of Band III in turn (or those given) and prints a line each: the level
(dB below full scale), the share of overloaded samples (above 0 — lower the gain), and where a
DAB signal syncs, its SNR, frequency offset, the ensemble and its stations. A channel without
DAB takes 2.8 s, one with an ensemble until its list is complete (about a second, at most
10 s): all of them in about two minutes. It needs the dongle to itself: rtl_tcp takes one
client, so not while `radiod serve` holds it.

## Offline

```
radiod scan <file.iq>          # the ensemble, its services, sync quality
radiod dump <file.iq> <dir>    # every DAB+ service as <dir>/<SId>.loas, its texts
                               # and pictures (<SId>.<n>.png), with statistics
```

The recording: unsigned 8-bit I/Q at 2.048 MS/s, as `rtl_sdr -s 2048000` writes it.

## Checks

- unit tests: FFT, Viterbi with errors and erasures, Reed–Solomon up to 5 errors,
  puncturing tables, PRBS, the rtl_tcp client against a stand-in server, the settings; the
  demodulator on silence and on noise with a dip as long as a null symbol (no frame, and it
  always comes back for more samples);
- `RADIOD_IQ=<file.iq> cargo test --release -p radiod --test sweep` — the sweep against a
  stand-in rtl_tcp: noise on the other channels (its level as computed, no false sync), the
  recording on its channel (the whole ensemble); against it in real time all 41 channels took
  1 min 53 s, 6% of a core;
- `RADIOD_IQ=<file.iq> cargo test -p radiod --test iq` — a real recording fed in pieces of
  odd lengths, as the network gives them: the same frames and FIC as in whole pieces;
- on two recordings of a real ensemble (60 s each): every frame synced, no FIB with a bad CRC,
  495–496 superframes of each station a minute (from the first after the start), no access
  unit with a bad CRC (protection EEP 3-A on the air; the others by the standard's tables); the audio checked
  with faad2 and with audiocore (the same frames in LOAS and in MP4 decode bit for bit alike).
