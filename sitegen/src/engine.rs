//! The text player's WebAssembly engine as site files: audiocore's module and the
//! worklet, under names made from their contents (`player/audiocore.<hash>.wasm`). A new
//! build of either gets a new name, so browsers may cache them for good (nginx sends
//! `immutable`) and still never keep an old one: the pages, revalidated on every visit,
//! point at the new names.

/// The worklet that runs the module (web/textplayer/worklet.js).
const WORKLET_JS: &str = include_str!("../../web/textplayer/worklet.js");

/// Engine files and their URLs.
pub struct Engine {
    pub wasm_url: String,
    pub worklet_url: String,
    /// A silent WAV the player loops beside the engine: media keys and the system's
    /// "now playing" need a media element playing (Web Audio alone has no media session).
    pub silence_url: String,
    /// SoundFonts for MIDI the visitor can pick (served by the web server from its own
    /// volume under `/soundfonts/`, not written by sitegen).
    pub soundfonts: Vec<Soundfont>,
    /// The MilkDrop plugin, if the server has its presets and textures.
    pub milkdrop: Option<Milkdrop>,
    /// Path relative to the www root → contents.
    pub files: Vec<(String, Vec<u8>)>,
}

/// The player's MilkDrop plugin (milkviz) as site files: its script, its engine and the
/// starter list under content names, our own presets (`milkviz/presets/quasar/`) under
/// `milkdrop/presets/quasar/`. The two preset packs and the textures are not sitegen's:
/// the chart's Job unpacks them onto a volume the web server serves under
/// `/milkdrop/presets/original/`, `/milkdrop/presets/cream/` and `/milkdrop/textures/`.
pub struct Milkdrop {
    pub script_url: String,
    pub wasm_url: String,
    pub list_url: String,
}

/// The plugin's script (web/milkviz/milkviz.js).
const MILKVIZ_JS: &str = include_str!("../../web/milkviz/milkviz.js");

/// The presets the plugin starts with (milkviz/presets/starter.txt).
pub const STARTER: &str = include_str!("../../milkviz/presets/starter.txt");

/// Our own presets, written by milkviz/presets/quasar/cubes.py (a test checks this list
/// against the folder).
pub const QUASAR: &[(&str, &[u8])] = &[
    (
        "extoor + Claude - spectrum cubes glow.milk",
        include_bytes!("../../milkviz/presets/quasar/extoor + Claude - spectrum cubes glow.milk"),
    ),
    (
        "extoor + Claude - spectrum cubes.milk",
        include_bytes!("../../milkviz/presets/quasar/extoor + Claude - spectrum cubes.milk"),
    ),
];

/// The preset the plugin opens with: ours, the MilkDrop 2 one (a line of the list).
pub const FIRST: &str = "quasar/extoor + Claude - spectrum cubes glow.milk\t2";

/// Where the presets and the textures are on the site.
pub const PRESETS_URL: &str = "/milkdrop/presets/";
pub const TEXTURES_URL: &str = "/milkdrop/textures/";

/// One SoundFont: its file under `/soundfonts/` and the title the player shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Soundfont {
    pub file: String,
    pub title: String,
}

impl Soundfont {
    /// From `FILE=TITLE` (`GeneralUser-GS.sf2=GeneralUser GS v2.0`). The file name is
    /// checked: letters, digits, `._-` and `.sf2` at the end, so it can only name a file
    /// in that one folder; the title must not be empty or hold control characters.
    pub fn parse(s: &str) -> Option<Self> {
        let (file, title) = s.split_once('=')?;
        let (file, title) = (file.trim(), title.trim());
        let name_ok = file.len() <= 100
            && file.ends_with(".sf2")
            && !file.starts_with('.')
            && file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        let title_ok = !title.is_empty()
            && title.chars().count() <= 60
            && !title.chars().any(char::is_control);
        (name_ok && title_ok).then(|| Self {
            file: file.to_owned(),
            title: title.to_owned(),
        })
    }

    /// The list from text: one `FILE=TITLE` a line, empty lines skipped.
    pub fn parse_list(text: &str) -> Result<Vec<Self>, String> {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| Self::parse(l).ok_or_else(|| l.to_owned()))
            .collect()
    }
}

impl Engine {
    /// From the bytes of `audiocore.wasm`.
    pub fn new(wasm: Vec<u8>) -> Self {
        let wasm_path = content_name("player", "audiocore", "wasm", &wasm);
        let worklet_path = content_name("player", "worklet", "js", WORKLET_JS.as_bytes());
        let silence = silent_wav();
        let silence_path = content_name("player", "silence", "wav", &silence);
        Self {
            wasm_url: format!("/{wasm_path}"),
            worklet_url: format!("/{worklet_path}"),
            silence_url: format!("/{silence_path}"),
            soundfonts: Vec::new(),
            milkdrop: None,
            files: vec![
                (wasm_path, wasm),
                (worklet_path, WORKLET_JS.as_bytes().to_vec()),
                (silence_path, silence),
            ],
        }
    }
}

impl Engine {
    /// Adds the MilkDrop plugin, from the bytes of `milkviz.wasm`.
    pub fn add_milkdrop(&mut self, wasm: Vec<u8>) {
        let script = content_name("player", "milkviz", "js", MILKVIZ_JS.as_bytes());
        let engine = content_name("player", "milkviz", "wasm", &wasm);
        let list = content_name("player", "milkdrop", "txt", STARTER.as_bytes());
        self.milkdrop = Some(Milkdrop {
            script_url: format!("/{script}"),
            wasm_url: format!("/{engine}"),
            list_url: format!("/{list}"),
        });
        self.files.push((script, MILKVIZ_JS.as_bytes().to_vec()));
        self.files.push((engine, wasm));
        self.files.push((list, STARTER.as_bytes().to_vec()));
        for (name, bytes) in QUASAR {
            self.files
                .push((format!("milkdrop/presets/quasar/{name}"), bytes.to_vec()));
        }
    }
}

/// Six seconds of silence: WAV, 8 kHz, mono, 8-bit (48 KB). Longer than 5 s, or Chrome
/// does not count it as a media player.
fn silent_wav() -> Vec<u8> {
    const RATE: u32 = 8000;
    let data = vec![0x80u8; (RATE * 6) as usize]; // 8-bit PCM is unsigned: 0x80 is zero
    let mut wav = Vec::with_capacity(44 + data.len());
    let len = |n: usize| (n as u32).to_le_bytes();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&len(36 + data.len()));
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes()); // sample rate
    wav.extend_from_slice(&RATE.to_le_bytes()); // bytes per second
    wav.extend_from_slice(&1u16.to_le_bytes()); // block align
    wav.extend_from_slice(&8u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&len(data.len()));
    wav.extend_from_slice(&data);
    wav
}

/// `<dir>/<stem>.<hash>.<ext>`: 64-bit FNV-1a of the contents, in hex. Not a security
/// hash: it only has to change when the contents do.
pub fn content_name(dir: &str, stem: &str, ext: &str, bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{dir}/{stem}.{hash:016x}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_presets_are_all_listed_and_the_first_opens_the_list() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../milkviz/presets/quasar");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".milk"))
            .collect();
        on_disk.sort();
        let mut listed: Vec<String> = QUASAR.iter().map(|(n, _)| n.to_string()).collect();
        listed.sort();
        assert_eq!(listed, on_disk);
        assert_eq!(STARTER.lines().next(), Some(FIRST));
        let mut e = Engine::new(b"\0asm".to_vec());
        e.add_milkdrop(b"\0asm".to_vec());
        let m = e.milkdrop.as_ref().unwrap();
        assert!(m.list_url.starts_with("/player/milkdrop.") && m.list_url.ends_with(".txt"));
        assert!(
            e.files
                .iter()
                .any(|(p, _)| p.starts_with("milkdrop/presets/quasar/"))
        );
    }

    #[test]
    fn names_follow_contents() {
        let a = Engine::new(b"\0asm one".to_vec());
        let b = Engine::new(b"\0asm two".to_vec());
        assert!(a.wasm_url.starts_with("/player/audiocore.") && a.wasm_url.ends_with(".wasm"));
        assert_ne!(a.wasm_url, b.wasm_url, "another module, another name");
        assert_eq!(
            a.worklet_url, b.worklet_url,
            "the same worklet, the same name"
        );
        assert_eq!(a.files.len(), 3);
        assert!(a.silence_url.ends_with(".wav"));
        // the name is the URL without the leading slash
        assert_eq!(format!("/{}", a.files[0].0), a.wasm_url);
        // the silence: a valid RIFF/WAVE header, six seconds of 8 kHz 8-bit mono
        let wav = silent_wav();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert_eq!(wav.len(), 44 + 48_000);
        // FNV-1a test vector
        assert_eq!(
            content_name("player", "x", "y", b"a"),
            "player/x.af63dc4c8601ec8c.y"
        );
    }

    #[test]
    fn soundfont_names_are_checked() {
        assert_eq!(
            Soundfont::parse("GeneralUser-GS.sf2 = GeneralUser GS v2.0"),
            Some(Soundfont {
                file: "GeneralUser-GS.sf2".into(),
                title: "GeneralUser GS v2.0".into()
            })
        );
        for bad in [
            "../x.sf2=X",
            "a/b.sf2=X",
            ".hidden.sf2=X",
            "x.sf3=X",
            "x.sf2=",
            "x.sf2",
            "x y.sf2=X",
            "x.sf2=a\u{7}b",
        ] {
            assert_eq!(Soundfont::parse(bad), None, "{bad}");
        }
        let list = Soundfont::parse_list("\nA.sf2=A\n\n  B.sf2=B  \n").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(Soundfont::parse_list("A.sf2=A\nbad").unwrap_err(), "bad");
    }
}
