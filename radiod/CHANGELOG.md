# Changelog

## 0.1.0 — 2026-12-20

- First version: a DAB+ receiver library and an offline tool. OFDM of transmission mode I
  (null-symbol sync, timing and whole-carrier offset from the phase reference symbol, fine
  frequency from the guard intervals, differential QPSK), the FIC (depuncturing, Viterbi,
  energy dispersal, CRC; FIGs 0/0, 0/1, 0/2, 1/0, 1/1), the MSC subchannels with equal error
  protection (time de-interleaving, depuncturing, Viterbi), DAB+ superframes (fire code,
  Reed–Solomon RS(120, 110), access units with their CRC) and LOAS/LATM framing that carries
  the 960-sample frames, SBR and PS.
- `radiod scan <file.iq>` lists the ensemble's services; `radiod dump <file.iq> <dir>` writes
  every DAB+ service as `<SId>.loas`.
