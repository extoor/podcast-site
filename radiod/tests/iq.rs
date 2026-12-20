//! A real recording (`RADIOD_IQ`: u8 I/Q at 2.048 MS/s, not in the repository) fed in pieces
//! of odd lengths, as a network read gives them: the same frames and FIC as in even pieces.

use radiod::fic::{Ensemble, Fic};
use radiod::ofdm::Demod;

fn run(iq: &[u8], piece: usize) -> (u64, Ensemble) {
    let (mut demod, mut fic, mut ensemble) = (Demod::new(), Fic::new(), Ensemble::default());
    for p in iq.chunks(piece) {
        demod.push(p, |f| fic.frame(&f.fic, &mut ensemble));
    }
    (demod.status().frames, ensemble)
}

#[test]
fn pieces_of_any_length() {
    let Ok(path) = std::env::var("RADIOD_IQ") else {
        return;
    };
    let iq = std::fs::read(path).unwrap();
    let iq = &iq[..iq.len().min(2_048_000 * 2 * 10)];
    let (frames, whole) = run(iq, 1 << 20);
    assert!(frames > 90, "{frames} frames");
    for piece in [4093, 65_535] {
        let (n, e) = run(iq, piece);
        assert_eq!(n, frames, "piece {piece}");
        assert_eq!((e.fibs, e.fib_errors), (whole.fibs, whole.fib_errors));
        assert_eq!(e.services.len(), whole.services.len());
    }
    assert_eq!(whole.fib_errors, 0);
}
