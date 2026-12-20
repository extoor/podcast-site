/*!
 * textplayer worklet: the audio thread of textplayer's WebAssembly engine.
 * MIT License.
 *
 * Loaded with audioContext.audioWorklet.addModule(); the compiled audiocore module comes
 * in processorOptions. Streams are fed with bytes by the page (see textplayer.js) and
 * played one after another; with `gapless` the next one starts on the very next sample.
 * A stream is MP3, FLAC (`kind: "flac"`), WAV (`kind: "wav"`; after a seek `first`,
 * the frame the bytes after its head start at), DSD (`kind: "dsd"`, DSF or DSDIFF; after
 * a seek `first`, the frame of the seek unit the bytes start at, and `skip`, the frames
 * the engine drops from there), Ogg Vorbis or Opus (`kind: "ogg"`; after a seek `target`, the frame
 * to start at: the engine finds a page in the bytes after the head and drops up to it), AAC
 * (`kind: "aac"`, ADTS or MP4; after a seek `target`, the frame to start at, and for ADTS
 * `at`, the file offset of the bytes; a stream asks for the bytes it needs, an MP4 its
 * `moov` box or a sample, with SBR one earlier, with { t: "want" }, and the page answers
 * { t: "jump" } and then those bytes) or VGM (`kind: "vgm"`, the bytes from the
 * file's start; after a seek `at`, the seconds it plays from), decoded as the bytes
 * come, or a tracker
 * module, `kind: "mod"` (MOD,
 * XM, S3M, IT, TFC (TurboFM), E-Tracker (SAA1099; `format` 8), and AY music: PT3, TurboSound too, PT2, STC, STP, ST3, PT1, SQT and ASC (`format` 1, 2, 3, 4, 5, 6, 7, from the
 * file's name), as on the machine `machine`, 0
 * Pentagon or 1 Spectrum 128; loaded once the whole file is in, rendered at the
 * context's rate, seeks within the stream).
 *
 * Messages from the page: { t: "open", id, trim, kind, machine, format }, { t: "data", id, buf },
 * { t: "end", id }, { t: "play", id }, { t: "next", id }, { t: "drop", id }, { t: "jump", id, at }
 * (AAC: the bytes that come next start at file offset `at`),
 * { t: "seek", id, at } (modules), { t: "pause" }, { t: "resume" }, { t: "gapless", on },
 * { t: "skip", id, frames } (that many frames of the stream decoded and dropped, a few
 * thousand a block: a silent copy that catches up with what is heard elsewhere),
 * { t: "prime", id, seconds, bytes } (how many seconds of the stream it waits for — 0: none,
 * it plays as the bytes come — and how many bytes those are, a guess before its bitrate is
 * known: a stream starts, after a seek or a stall goes on, only once it has that much in,
 * or all of it),
 * { t: "font", id, at, buf } and { t: "fonted", id } (MIDI: parts of its SoundFont, `font`
 * in "open" the page's number of it, then the parts asked for are all in; { t: "fail", id }
 * when it has none),
 * { t: "ay", chip, stereo } (AY music: 0 AY / 1 YM; 0 ABC, 1 ACB, 2 mono;
 * at once, also for what is playing), { t: "resample", mode } (the quality a stream at
 * another rate than the context's is converted at: "best" — the default —, "high",
 * "fast"; for the streams opened from then on).
 * To the page: { t: "format", id, rate, total, bitrate, start, padding } (FLAC, WAV and
 * DSD also `seek`, `block`; DSD `granule` and `warm`),
 * { t: "time", id, frames, pending, nextId, nextPending, load, worst, mem } (`load`: the share of
 * the time since the last report this thread spent in the player's code, `worst`: the
 * longest render quantum then, ms, `mem`: the engine's memory, bytes — for the debug page;
 * the clock here is Date.now(), whole milliseconds: `load` is right on average, `worst`
 * to a millisecond), { t: "waiting", id },
 * { t: "seeked", id, at }, { t: "error", id }, { t: "ended", id, next },
 * { t: "need", id, ranges } (MIDI: the SoundFont's parts, [offset, length] each),
 * { t: "want", id, at } (AAC in MP4: the bytes from file offset `at`, instead of those that follow),
 * { t: "unsupported", id, kind } (an engine built without the format: no stream is made);
 * for a module's tracker views { t: "patterns", id, buf } once (MOD, XM: the patterns as
 * audiocore's bytes) and { t: "rows", id, ev } as it plays (the rows and ticks just
 * rendered, audiocore's event words).
 */
"use strict";

// how often the position goes to the page, in render quanta of 128 frames (~0.1 s)
const REPORT_EVERY = 32;
// Seconds of sound a stream holds before it is heard, until the page says (`prime`: the
// site's Buffering settings): at its start, after a seek and when the bytes ran out.
// Started on its first bytes, a heavy stream (DSD) on a slow line plays a moment, stops,
// plays a moment: a stutter until the download is ahead.
const PRIME = 3;
// the bytes held before anything says how many those seconds are (the page fetches 200 KB
// before it knows: less than that)
const PRIME_UNKNOWN = 100000;
// Declicking: where the sound breaks off (a switch, a seek, a pause, the network), the
// last sample goes down to zero over this many frames, and the sound that follows comes
// up from zero over as many (~5 ms): a jump from the middle of a wave to silence, or to
// another wave, is a click. A gapless change of tracks is no break.
const FADE = 256;

class TextPlayerProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const o = options.processorOptions;
    this.w = new WebAssembly.Instance(o.module, {}).exports;
    this.gapless = !!o.gapless;
    this.streams = new Map();          // id -> stream state
    this.cur = null;                   // the stream playing
    this.next = null;                  // the one to follow it seamlessly (gapless)
    this.paused = false;
    this.quanta = 0;
    this.waiting = 0;   // the stream it said "waiting" for (once a stall, per stream)
    this.last = [0, 0];                // the last frame sent out, while the sound goes on
    this.sounding = false;
    this.held = [0, 0, 0];             // the frame fading out, frames left of it
    this.ramp = 0;                     // frames left of the fade-in
    this.cut = false;                  // a break asked for (a switch, a seek)
    // the time spent here since the last report (ms), its longest quantum, and when it
    // was (the debug page; Date.now: the only clock an AudioWorklet has)
    this.busy = 0;
    this.worst = 0;
    this.since = Date.now();
    this.port.onmessage = (e) => {
      const t0 = Date.now();
      this.message(e.data);
      this.busy += Date.now() - t0;
    };
    // the engine's version, for the player's About (major << 16 | minor << 8 | patch)
    const v = this.w.audiocore_version ? this.w.audiocore_version() : 0;
    this.port.postMessage({ t: "engine", version: v ? `${v >> 16}.${(v >> 8) & 255}.${v & 255}` : "" });
  }

  message(m) {
    const w = this.w, st = this.streams.get(m.id);
    switch (m.t) {
      case "open": {
        // a build of the engine without the format (Cargo features): the page plays it
        // another way (the browser's own <audio>)
        const make = { mp3: w.mp3_new, flac: w.flac_new, wav: w.wav_new, dsd: w.dsd_new, ogg: w.ogg_new,
          aac: w.aac_new, vgm: w.vgm_new, mod: w.mod_new }[m.kind || "mp3"];
        if (!make) { this.port.postMessage({ t: "unsupported", id: m.id, kind: m.kind || "mp3" }); break; }
        const mod = m.kind === "mod", wav = m.kind === "wav", vgm = m.kind === "vgm";
        const dsd = m.kind === "dsd", ogg = m.kind === "ogg", aac = m.kind === "aac";
        // FLAC, WAV, DSD, Ogg, AAC and VGM: streams the flac_* functions play
        const flac = wav || vgm || dsd || ogg || aac || m.kind === "flac";
        // a module gets its handle once all of it is in (h -1 until then); MP3, FLAC and
        // WAV stream as they download
        const h = mod ? -1 : wav ? w.wav_new(m.first || 0) : dsd ? w.dsd_new(m.first || 0, m.skip || 0) : ogg ? w.ogg_new(m.target || 0)
          : aac ? w.aac_new(m.target || 0)
          : vgm ? w.vgm_new(m.at || 0) : flac ? w.flac_new() : w.mp3_new();
        if (!mod && !flac && m.trim) w.mp3_trim_end(h, m.trim);
        // FLAC after a seek: the samples from the seek point to the target are dropped,
        // and the page is told where it landed once the first frame is decoded
        // (DSD, Ogg and AAC drop their own: where they say they start is the target already)
        if (flac && !dsd && !ogg && !aac && m.skip) w.flac_skip(h, m.skip);
        // ADTS after a seek: the file offset its bytes start at (with SBR the engine asks
        // for earlier ones, to its next header)
        if (aac && m.at > 0) w.aac_jump(h, m.at);
        // frames: output frames played (context rate); rs: the engine's converter to the
        // context's rate (-1: none yet)
        this.streams.set(m.id, { id: m.id, mod, flac, h, frames: 0, rate: 0, told: false, rs: -1,
          parts: [], size: 0, failed: false, seekTo: -1, machine: m.machine | 0, format: m.format | 0, font: m.font | 0,
          seek: !!m.seek, skip: dsd || ogg || aac ? 0 : m.skip || 0, aac, wanted: -1, tools: 0,
          // held silent until PRIME seconds are in (a module: whole, nothing to wait for)
          hold: !mod, prime: m.prime | 0, primeSecs: PRIME, all: false });
        break;
      }
      case "jump":
        if (st && st.aac) { w.aac_jump(st.h, m.at); st.wanted = -1; }
        break;
      case "data":
        if (st && st.mod) {
          st.parts.push(new Uint8Array(m.buf));
          st.size += m.buf.byteLength;
        } else if (st) {
          this.input(new Uint8Array(m.buf));
          if (st.flac) w.flac_push(st.h, m.buf.byteLength);
          else w.mp3_push(st.h, m.buf.byteLength);
          this.want(st);
        }
        break;
      case "end":
        if (st) st.all = true;
        if (st && st.mod) this.load(st);
        else if (st && st.flac) { w.flac_finish(st.h); this.want(st); }
        else if (st) w.mp3_finish(st.h);
        break;
      case "font":
        if (st && st.mod && st.h >= 0 && this.w.midi_give) {
          this.input(new Uint8Array(m.buf));
          this.w.midi_give(st.h, m.at, m.buf.byteLength);
        }
        break;
      case "fonted":
        if (st && st.mod) this.need(st);
        break;
      case "fail":
        // the page can't give what it needs (MIDI without a SoundFont): it ends
        if (st) { st.failed = true; this.port.postMessage({ t: "error", id: st.id }); }
        break;
      case "seek":
        if (st && st.mod) {
          if (st.h >= 0) this.seek(st, m.at);
          else st.seekTo = m.at;
        }
        break;
      case "prime":
        if (st) {
          st.prime = m.bytes | 0;
          if (Number.isFinite(m.seconds) && m.seconds >= 0) st.primeSecs = m.seconds;
        }
        break;
      case "play":
        if (st) st.hold = !st.mod;
        if (this.cur && this.cur !== st) this.drop(this.cur);
        this.cut = true;
        if (this.next === st) this.next = null;
        this.cur = st || null;
        break;
      case "next":
        if (this.next && this.next !== st) this.drop(this.next);
        this.next = st || null;
        break;
      case "drop":
        if (st) this.drop(st);
        break;
      case "pause": this.paused = true; break;
      case "resume": this.paused = false; break;
      case "gapless": this.gapless = !!m.on; break;
      case "skip":
        if (st) st.drain = Math.max(0, Math.min(m.frames | 0, 1 << 22));
        break;
      case "ay":
        if (this.w.ay_chip) { this.w.ay_chip(m.chip | 0); this.w.ay_stereo(m.stereo | 0); }
        break;
      // the resampler's quality for the streams opened from now on (an engine before
      // audiocore 0.21.0 has one: its own)
      case "resample":
        if (this.w.rs_quality) this.w.rs_quality({ high: 1, fast: 2 }[m.mode] || 0);
        break;
    }
  }

  // AAC in MP4: the bytes it needs from elsewhere in the file (its `moov` box, a
  // sample), asked of the page once
  want(st) {
    if (!st.aac) return;
    const at = this.w.aac_want(st.h);
    if (at >= 0 && at !== st.wanted) {
      st.wanted = at;
      this.port.postMessage({ t: "want", id: st.id, at });
    }
  }

  // copies bytes into the module's input buffer
  input(bytes) {
    const at = this.w.input_buffer(bytes.length);    // may grow memory: before .buffer
    new Uint8Array(this.w.memory.buffer, at, bytes.length).set(bytes);
  }

  // a module's whole file is in: load it and tell the page its length
  load(st) {
    const w = this.w, bytes = new Uint8Array(st.size);
    let at = 0;
    for (const p of st.parts) { bytes.set(p, at); at += p.length; }
    st.parts = [];
    this.input(bytes);
    if (w.ay_machine) w.ay_machine(st.machine);     // for AY music: the machine it plays as
    if (w.ay_format) w.ay_format(st.format);        // and its format (PT2, STC, STP, ST3, PT1, SQT, ASC: by the name)
    if (w.midi_font) w.midi_font(st.font);          // MIDI: the SoundFont it plays on
    const h = w.mod_new(bytes.length, sampleRate);
    if ((h >>> 0) === 0xffffffff) {            // u32::MAX: not a module (an i32 in JS)
      st.failed = true;
      this.port.postMessage({ t: "error", id: st.id });
      return;
    }
    st.h = h;
    // the rate it renders at: the context's, but FLAC's, TFC's and E-Tracker's own (resampled below, as MP3)
    st.rate = w.mod_rate ? w.mod_rate(h, sampleRate) : sampleRate;
    st.told = true;
    this.port.postMessage({
      t: "format", id: st.id, rate: st.rate, total: Math.round(w.mod_duration(h) * st.rate),
      bitrate: 0, start: 0, padding: 0,
    });
    // the patterns for the pattern view, once (copied out: the module's memory moves)
    const len = w.mod_patterns(h);
    if (len) {
      const buf = new Uint8Array(w.memory.buffer, w.bytes_buffer(), len).slice().buffer;
      this.port.postMessage({ t: "patterns", id: st.id, buf }, [buf]);
    }
    if (st.seekTo >= 0) this.seek(st, st.seekTo);
    this.need(st);
  }

  // MIDI: the parts of its SoundFont it still needs, asked of the page (none: it plays)
  need(st) {
    const w = this.w;
    if (!w.midi_need || st.h < 0) return;
    const n = w.midi_need(st.h);
    if (!n) return;
    const words = new Uint32Array(w.memory.buffer, w.words_buffer(), 2 * n);
    const ranges = [];
    for (let i = 0; i < n; i++) ranges.push([words[2 * i], words[2 * i + 1]]);
    this.port.postMessage({ t: "need", id: st.id, ranges });
  }

  seek(st, at) {
    this.cut = true;
    const landed = this.w.mod_seek(st.h, at);
    st.frames = 0;
    // the converter starts afresh at the new place (FLAC at another rate)
    this.unconvert(st);
    this.port.postMessage({ t: "seeked", id: st.id, at: landed });
  }

  // the stream has played out (or can't play at all)
  ended(st) {
    return this.decoded(st) && (st.rs < 0 || !!this.w.rs_ended(st.rs));
  }

  // the stream's decoder has given everything
  decoded(st) {
    if (st.mod) return st.failed || (st.h >= 0 && !!this.w.mod_ended(st.h));
    if (st.flac) return !!this.w.flac_ended(st.h);
    return !!this.w.mp3_ended(st.h);
  }

  unconvert(st) {
    if (st.rs >= 0) this.w.rs_free(st.rs);
    st.rs = -1;
  }

  // the bytes that are the seconds `st` waits for: by its bitrate once decoding says it,
  // else the page's guess; not waiting — any byte
  prime(st) {
    if (!st.primeSecs) return 1;
    const w = this.w;
    const kbps = !st.told ? 0 : st.flac ? w.flac_bitrate(st.h) : w.mp3_bitrate(st.h);
    if (kbps) return Math.max(st.prime, kbps * 125 * st.primeSecs);
    return st.prime || PRIME_UNKNOWN;
  }

  // compressed bytes not decoded yet (a module: none once loaded)
  pending(st) {
    if (st.mod) return st.h >= 0 ? 0 : st.size;
    if (st.flac) return this.w.flac_pending_bytes(st.h);
    return this.w.mp3_pending_bytes(st.h);
  }

  drop(st) {
    if (st.flac) this.w.flac_free(st.h);
    else if (!st.mod) this.w.mp3_free(st.h);
    else if (st.h >= 0) this.w.mod_free(st.h);
    this.unconvert(st);
    this.streams.delete(st.id);
    if (this.cur === st) this.cur = null;
    if (this.next === st) this.next = null;
  }

  // Up to `n` stereo frames of `st` at the stream's own rate; returns a view (valid until
  // the next call into the module) and the count.
  pull(st, n) {
    const w = this.w;
    const at = w.output_buffer(n);
    if (st.mod) {
      const got = st.h >= 0 ? w.mod_read(st.h, n) : 0;
      // the rows and ticks of what was just rendered, for the tracker views
      const k = got ? w.mod_events(st.h) : 0;
      if (k) {
        const ev = new Uint32Array(w.memory.buffer, w.words_buffer(), k).slice();
        this.port.postMessage({ t: "rows", id: st.id, ev }, [ev.buffer]);
      }
      // the output buffer's address again: mod_events may have grown the memory
      return [new Float32Array(w.memory.buffer, w.output_buffer(n), got * 2), got];
    }
    if (st.flac) {
      const got = w.flac_read(st.h, n);
      if (!got) this.want(st);
      if (!st.told && got) {
        st.told = true;
        st.rate = w.flac_sample_rate(st.h);
        // the seek points (SEEKTABLE): sample, offset from the first frame
        const seek = [];
        for (let i = 0, k = w.flac_seek_count(st.h); i < k; i++) seek.push([w.flac_seek_sample(st.h, i), w.flac_seek_offset(st.h, i)]);
        this.port.postMessage({
          t: "format", id: st.id, rate: st.rate, total: w.flac_total_frames(st.h),
          bitrate: w.flac_bitrate(st.h), start: w.flac_audio_start(st.h), padding: 0, seek,
          block: w.wav_block ? w.wav_block(st.h) : 0,   // WAV: bytes per frame (its seeks); DSD: per seek unit
          granule: w.dsd_granule ? w.dsd_granule(st.h) : 0,   // DSD: frames per seek unit
          warm: w.dsd_warmup ? w.dsd_warmup(st.h) : 0,        // DSD: frames a seek drops at least
        });
        // after a seek: where it landed (a seek point and the skip: the target; else the
        // frame found after the byte guessed; WAV: the frame it was opened at)
        const first = w.flac_first_sample(st.h);
        if (st.seek && first >= 0) this.port.postMessage({ t: "seeked", id: st.id, at: (first + st.skip) / st.rate });
      }
      // AAC: the tools of HE-AAC as they show (parametric stereo may start later)
      if (st.aac && got && w.aac_tools) {
        const tools = w.aac_tools(st.h);
        if (tools & ~st.tools) { st.tools |= tools; this.port.postMessage({ t: "tools", id: st.id, tools: st.tools, rate: st.rate }); }
      }
      return [new Float32Array(w.memory.buffer, w.output_buffer(n), got * 2), got];
    }
    const got = w.mp3_read(st.h, n);
    if (!st.told && got) {
      st.told = true;
      st.rate = w.mp3_sample_rate(st.h);
      this.port.postMessage({
        t: "format", id: st.id, rate: st.rate, total: w.mp3_total_frames(st.h),
        bitrate: w.mp3_bitrate(st.h), start: w.mp3_audio_start(st.h), padding: w.mp3_end_padding(st.h),
      });
    }
    return [new Float32Array(w.memory.buffer, at, got * 2), got];
  }

  // Fills L/R from `off` with frames of `st`; returns how many were written. A stream at
  // another rate than the context goes through the engine's sample-rate converter (a
  // windowed sinc): the context runs at the device's own rate, so this is the only
  // conversion the sound gets.
  fill(st, L, R, off) {
    const w = this.w, want = L.length - off;
    const copy = (pcm, got) => { for (let i = 0; i < got; i++) { L[off + i] = pcm[2 * i]; R[off + i] = pcm[2 * i + 1]; } };
    if (st.rs < 0) {
      // the rate is known once the first frames are decoded: those go through the
      // converter too when it is another
      const fresh = !st.rate;
      if (!fresh && st.rate === sampleRate) {
        const [pcm, got] = this.pull(st, want);
        copy(pcm, got);
        return got;
      }
      if (fresh) {
        const [pcm, got] = this.pull(st, want);
        if (!got) return 0;
        if (st.rate === sampleRate) { copy(pcm, got); return got; }
        st.rs = w.rs_new(st.rate, sampleRate);
        w.rs_push(st.rs, got);
      } else st.rs = w.rs_new(st.rate, sampleRate);
    }
    for (let need = w.rs_need(st.rs, want); need > 0;) {
      const [, got] = this.pull(st, Math.min(need, 4096));
      if (!got) {
        if (this.decoded(st)) w.rs_finish(st.rs);
        break;
      }
      w.rs_push(st.rs, got);
      need -= got;
    }
    w.output_buffer(want);
    const got = w.rs_read(st.rs, want);
    // the buffer's address after the call: the memory may have grown
    copy(new Float32Array(w.memory.buffer, w.output_buffer(want), got * 2), got);
    return got;
  }

  process(inputs, outputs) {
    const t0 = Date.now();
    this.render(outputs[0]);
    const spent = Date.now() - t0;
    this.busy += spent;
    if (spent > this.worst) this.worst = spent;
    if (this.cur && ++this.quanta >= REPORT_EVERY) {
      this.quanta = 0;
      const next = this.next, now = Date.now();
      this.port.postMessage({
        t: "time", id: this.cur.id, frames: this.cur.frames, pending: this.pending(this.cur),
        nextId: next ? next.id : null, nextPending: next ? this.pending(next) : 0,
        load: now > this.since ? this.busy / (now - this.since) : 0, worst: this.worst, mem: this.w.memory.buffer.byteLength,
      });
      this.busy = 0;
      this.worst = 0;
      this.since = now;
    }
    return true;
  }

  render(out) {
    const L = out[0], R = out[1] || out[0];
    let off = 0;
    if (!this.paused) {
      while (this.cur && off < L.length) {
        const st = this.cur;
        if (st.hold) {
          if (st.all || this.pending(st) >= this.prime(st)) st.hold = false;
          else {
            if (this.waiting !== st.id) this.port.postMessage({ t: "waiting", id: st.id });
            this.waiting = st.id;
            break;
          }
        }
        // frames to drop (skip): a few thousand a block, so a long skip doesn't stall it
        for (let left = 4096; st.drain > 0 && left > 0;) {
          const a = this.scratch || (this.scratch = [new Float32Array(1024), new Float32Array(1024)]);
          const n = Math.min(st.drain, left, 1024), got = this.fill(st, a[0].subarray(0, n), a[1].subarray(0, n), 0);
          if (!got) break;
          st.frames += got;
          st.drain -= got;
          left -= got;
        }
        const got = this.fill(st, L, R, off);
        off += got;
        st.frames += got;
        if (off >= L.length) break;
        if (!this.ended(st)) {
          // the bytes ran out before the end: wait for the network, until a few
          // seconds are in again (not on with every piece that comes)
          if (this.waiting !== st.id) this.port.postMessage({ t: "waiting", id: st.id });
          this.waiting = st.id;
          st.hold = !st.mod;
          break;
        }
        // the end of the track: with gapless, the next one goes on in this very block
        const next = this.gapless ? this.next : null;
        this.port.postMessage({ t: "ended", id: st.id, next: next ? next.id : null });
        this.drop(st);
        this.cur = next;
        this.next = null;
        // gapless: it goes on at once, with what it has
        if (next) next.hold = false;
      }
      if (off === L.length) this.waiting = 0;
    }
    L.fill(0, off);
    if (R !== L) R.fill(0, off);
    this.declick(L, R, off);
  }
}

// `off` frames of sound were written into L/R this quantum, the rest is silence.
TextPlayerProcessor.prototype.declick = function (L, R, off) {
  const n = L.length, two = R !== L;
  // the level heard last: a fade going on goes on from where it is; silence (a pause
  // already faded) has nothing to fade
  const level = (fallback) => {
    const [hl, hr, hk] = this.held;
    return hk > 0 ? [hl * hk / FADE, hr * hk / FADE] : fallback;
  };
  let at = 0;
  // a cut (a switch, a seek): what is in L/R from frame 0 is the new sound
  if (this.cut) {
    const [l, r] = level(this.sounding ? this.last : [0, 0]);
    this.held = [l, r, FADE];
    this.ramp = FADE;
    this.cut = false;
  }
  // the sound after a break comes up from zero
  for (let i = 0; i < off && this.ramp > 0; i++) {
    const g = 1 - this.ramp / FADE;
    L[i] *= g;
    if (two) R[i] *= g;
    this.ramp--;
  }
  // the sound ran out at `off` (a pause, the end, the network): its last frame fades
  // from there, and what comes next comes up from zero
  if (this.sounding && off < n && this.held[2] === 0) {
    const [l, r] = off ? [L[off - 1], R[off - 1]] : this.last;
    this.held = [l, r, FADE];
    this.ramp = FADE;
    at = off;
  }
  // the broken-off level goes down to zero, added to what follows
  for (let i = at; i < n && this.held[2] > 0; i++) {
    const g = this.held[2] / FADE;
    L[i] += this.held[0] * g;
    if (two) R[i] += this.held[1] * g;
    this.held[2]--;
  }
  if (off === n) this.last = [L[n - 1], R[n - 1]];
  this.sounding = off === n;
};

registerProcessor("textplayer", TextPlayerProcessor);
