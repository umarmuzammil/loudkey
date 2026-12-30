//! loudkey command line: Telegram's on-device ASR (INT4 Zipformer, ~28-38 MB per language pack).
//!
//!   loudkey langs                       languages the model file knows
//!   loudkey file  [opts] AUDIO          transcribe a wav file (the .cmd wrapper converts other formats)
//!   loudkey mic   [opts]                live dictation from the microphone; press Enter to stop
//!
//! Everything is mono float 16 kHz inside: files and microphones at other rates are resampled here.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tinyasr::{Event, Models, Options, Word};

const SR: u32 = 16_000;

#[cfg(windows)]
mod inject;
mod mic;
/// Options that take no value.
const NO_VALUE: &[&str] = &["no-para", "quiet", "low-cpu", "help", "eou"];

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

// ------------------------------------------------------------------ arguments

struct Args {
    rest: Vec<String>,
    opt: BTreeMap<String, String>,
    flag: Vec<String>,
}

impl Args {
    fn parse(args: &[String]) -> Args {
        let mut a = Args { rest: Vec::new(), opt: BTreeMap::new(), flag: Vec::new() };
        let mut i = 0;
        while i < args.len() {
            let t = &args[i];
            if let Some(k) = t.strip_prefix("--") {
                let wants_value = i + 1 < args.len() && !args[i + 1].starts_with("--") && !NO_VALUE.contains(&k);
                if wants_value {
                    a.opt.insert(k.to_string(), args[i + 1].clone());
                    i += 1;
                } else {
                    a.flag.push(k.to_string());
                }
            } else {
                a.rest.push(t.clone());
            }
            i += 1;
        }
        a
    }
    fn get(&self, k: &str, def: &str) -> String {
        self.opt
            .get(k)
            .cloned()
            .or_else(|| std::env::var(format!("TINYASR_{}", k.to_uppercase())).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| def.to_string())
    }
    fn num<T: std::str::FromStr>(&self, k: &str, def: T) -> T {
        self.opt.get(k).and_then(|v| v.parse().ok()).unwrap_or(def)
    }
    fn has(&self, k: &str) -> bool {
        self.flag.iter().any(|f| f == k)
    }
    fn path(&self, k: &str, dir: &Path, file: &str) -> PathBuf {
        match self.opt.get(k) {
            Some(p) => PathBuf::from(p),
            None => match std::env::var(format!("TINYASR_{}", k.to_uppercase())) {
                Ok(p) if !p.is_empty() => PathBuf::from(p),
                _ => dir.join(file),
            },
        }
    }
    /// Hotwords to bias the beam search toward: --context "phrase;other phrase;".
    fn hotwords(&self) -> (Vec<String>, f32) {
        let list = self.get("context", "");
        (list.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(), self.num("ctx-score", 1.3f32))
    }
}

// ------------------------------------------------------------------ model files

/// The models folder: --models, LOUDKEY_MODELS, or the first `models` directory walking up from
/// the executable, so target\release\<name>.exe finds the models folder a few levels up.
fn models_dir(a: &Args) -> PathBuf {
    if let Some(d) = a.opt.get("models") {
        return PathBuf::from(d);
    }
    if let Ok(d) = std::env::var("LOUDKEY_MODELS") {
        if !d.is_empty() {
            return PathBuf::from(d);
        }
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let mut dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    for _ in 0..6 {
        let cand = dir.join("models");
        if cand.is_dir() {
            return cand;
        }
        match dir.parent() {
            Some(p) => dir = p.to_path_buf(),
            None => break,
        }
    }
    dir.join("models")
}

fn load_models(a: &Args, quiet: bool) -> Result<Models, String> {
    let dir = models_dir(a);
    let asr = a.path("model", &dir, "en-es-it-pt.tzf");
    let vad = a.path("vad", &dir, "silero_vad.onnx");
    for p in [&asr, &vad] {
        if !p.is_file() {
            return Err(format!("model file not found: {}  (scripts/get_model.cmd en downloads the packs)", p.display()));
        }
    }
    let t = Instant::now();
    let mut m = Models::load_file(&asr, &vad).map_err(|e| format!("load {}: {e}", asr.display()))?;
    if !a.has("no-para") {
        let par = a.path("para", &dir, "tinypar.tpar");
        if par.is_file() {
            m.set_para_file(Some(&par)).map_err(|e| format!("{}: {e}", par.display()))?;
        }
    }
    let threads: usize = a.num("threads", std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8));
    m.set_threads(threads);
    if !quiet {
        eprintln!(
            "model {}  languages: {}  loaded in {:.2}s  {} thread(s)",
            asr.file_name().and_then(|s| s.to_str()).unwrap_or("?"),
            m.langs().join(", "),
            t.elapsed().as_secs_f64(),
            threads
        );
    }
    Ok(m)
}

fn options(a: &Args) -> Options {
    Options {
        clock: Some(Box::new(|| Instant::now().elapsed().as_secs_f64())),
        decode_rtf: 0.1,
        beam: a.num("beam", 4usize).max(1),
        low_cpu: a.has("low-cpu"),
    }
}

// ------------------------------------------------------------------ words to text

/// Join recognized words into text the way the library does: `join` words attach to the previous one
/// (Chinese characters, and word pieces), everything else gets a space.
fn join(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        if w.text == "\n" || w.text == "\n\n" {
            if !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        if !out.is_empty() && !w.join && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

fn srt_time(t: f32) -> String {
    let ms = (t.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Cues of at most 8 words / 6 seconds, cut at sentence ends when possible.
fn write_srt(words: &[Word], path: &Path) -> Result<(), String> {
    let mut cues: Vec<(f32, f32, String)> = Vec::new();
    let mut cur: Vec<Word> = Vec::new();
    let flush = |cur: &mut Vec<Word>, cues: &mut Vec<(f32, f32, String)>| {
        if cur.is_empty() {
            return;
        }
        cues.push((cur[0].start, cur[cur.len() - 1].end, join(cur)));
        cur.clear();
    };
    for w in words {
        if w.text == "\n" || w.text == "\n\n" {
            continue;
        }
        if !cur.is_empty()
            && (cur.len() >= 8
                || w.end - cur[0].start > 6.0
                || (cur.len() >= 3 && matches!(w.text.as_str(), "." | "?" | "!" | ".\"")))
        {
            flush(&mut cur, &mut cues);
        }
        cur.push(w.clone());
    }
    flush(&mut cur, &mut cues);
    let mut s = String::new();
    for (i, (a, b, t)) in cues.iter().enumerate() {
        s.push_str(&format!("{}\n{} --> {}\n{t}\n\n", i + 1, srt_time(*a), srt_time(*b)));
    }
    std::fs::write(path, s).map_err(|e| format!("write {}: {e}", path.display()))
}

fn write_json(words: &[Word], path: &Path) -> Result<(), String> {
    let mut s = String::from("[\n");
    for (i, w) in words.iter().enumerate() {
        s.push_str(&format!(
            "  {{\"text\": {}, \"start\": {:.3}, \"end\": {:.3}, \"join\": {}}}{}\n",
            json_str(&w.text),
            w.start,
            w.end,
            w.join,
            if i + 1 < words.len() { "," } else { "" }
        ));
    }
    std::fs::write(path, format!("{s}]")).map_err(|e| format!("write {}: {e}", path.display()))
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ------------------------------------------------------------------ audio files

/// Read a RIFF wav (8/16/24/32-bit PCM or 32/64-bit float, any channel count or rate) as mono f32
/// in [-1, 1], resampled to 16 kHz.
fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?
        .read_to_end(&mut buf)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    if buf.len() < 12 || &buf[0..4] != b"RIFF" || &buf[8..12] != b"WAVE" {
        return Err(format!(
            "{}: not a wav - convert it first (ffmpeg -i in.ext -ac 1 -ar 16000 out.wav), or use transcribe.cmd",
            path.display()
        ));
    }
    let mut rate = 0u32;
    let mut ch = 0u16;
    let mut bits = 0u16;
    let mut format = 0u16;
    let mut data = (0usize, 0usize);
    let mut i = 12;
    while i + 8 <= buf.len() {
        let id = [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]];
        let size = u32::from_le_bytes([buf[i + 4], buf[i + 5], buf[i + 6], buf[i + 7]]) as usize;
        let body = i + 8;
        let end = (body + size).min(buf.len());
        if id == *b"fmt " && end >= body + 16 {
            format = u16::from_le_bytes([buf[body], buf[body + 1]]);
            ch = u16::from_le_bytes([buf[body + 2], buf[body + 3]]);
            rate = u32::from_le_bytes([buf[body + 4], buf[body + 5], buf[body + 6], buf[body + 7]]);
            bits = u16::from_le_bytes([buf[body + 14], buf[body + 15]]);
            if format == 0xfffe && end >= body + 26 {
                format = u16::from_le_bytes([buf[body + 24], buf[body + 25]]);
            }
        } else if id == *b"data" {
            data = (body, end - body);
        }
        i = end + (size & 1);
    }
    if rate == 0 || ch == 0 || bits == 0 {
        return Err("wav: no usable fmt chunk".to_string());
    }
    let bytes_per = (bits / 8) as usize;
    let frame = bytes_per * ch as usize;
    let n = data.1 / frame;
    let mut mono = vec![0f32; n];
    for s in 0..n {
        let mut acc = 0f32;
        for c in 0..ch as usize {
            let o = data.0 + (s * ch as usize + c) * bytes_per;
            acc += match (format, bits) {
                (1, 8) => (buf[o] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([buf[o], buf[o + 1]]) as f32 / 32768.0,
                (1, 24) => (i32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], 0]) << 8 >> 8) as f32 / 8_388_608.0,
                (1, 32) => i32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]) as f32 / 2_147_483_648.0,
                (3, 32) => f32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]),
                (3, 64) => f64::from_le_bytes([
                    buf[o], buf[o + 1], buf[o + 2], buf[o + 3], buf[o + 4], buf[o + 5], buf[o + 6], buf[o + 7],
                ]) as f32,
                _ => return Err(format!("wav: unsupported format {format} / {bits} bit - convert with ffmpeg")),
            };
        }
        mono[s] = acc / ch as f32;
    }
    if rate != SR {
        mono = resample(&mono, rate, SR);
    }
    Ok(mono)
}

fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || x.is_empty() {
        return x.to_vec();
    }
    let n = (x.len() as u64 * to as u64 / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..n)
        .map(|i| {
            let p = i as f64 * step;
            let k = p as usize;
            let f = (p - k as f64) as f32;
            let a = x[k];
            let b = x.get(k + 1).copied().unwrap_or(a);
            a + (b - a) * f
        })
        .collect()
}

/// Machine-readable lines for a front end (the Windows GUI) to follow: `--status` makes talk
/// mode print `#ready`, `#state listening|thinking|idle`, `#partial <text>` and `#text <final>`.
fn emit(status: bool, line: &str) {
    if status {
        println!("{line}");
    }
}

/// Push-to-talk: hold a key, speak, release, and the recognised text is put where the
/// user works (typed, pasted, or on the clipboard). Windows only for now: the injection
/// side is Win32 SendInput.
#[cfg(windows)]
fn talk_mode(models: &Models, a: &Args, hot: &[String], score: f32, quiet: bool) -> Result<(), String> {
    let keyname = a.get("key", "rctrl");
    let vk = inject::key_of(&keyname)?;
    if let Some(text) = a.opt.get("demo") {
        let wait = a.num("delay", 1500u64);
        eprintln!("click into the window you want to type in - typing in {wait} ms");
        std::thread::sleep(Duration::from_millis(wait));
        inject::type_text(text);
        if !a.has("no-clip") {
            let _ = inject::set_clipboard_text(text);
            eprintln!("(also on the clipboard)");
        }
        if a.has("enter") {
            inject::enter();
        }
        return Ok(());
    }
    let paste = a.has("paste");
    let clip = a.has("clip");
    let cue = a.has("beep");
    let status = a.has("status");
    let dry = a.has("dry");
    let delay = a.num("delay", 200u64);
    let tail = a.num("tail", 400u64);
    let min_hold = a.num("min-hold", 300u64);
    let max_secs = a.num("max-secs", 60f64);
    let lang = a.get("lang", "en");
    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(120);
    let _stream = mic::open(tx).map_err(|e| format!("microphone: {e}"))?;
    emit(status, "#ready");
    eprintln!(
        "hold {keyname}, speak, release -> {} - Ctrl+C quits",
        if dry {
            "printed here"
        } else if clip {
            "copied to the clipboard (Ctrl+V it wherever you want)"
        } else if paste {
            "pasted into the focused window"
        } else {
            "typed into the focused window"
        }
    );
    loop {
        while !inject::held(vk) {
            std::thread::sleep(Duration::from_millis(15));
        }
        emit(status, "#state listening");
        let caps_before = inject::caps_on();
        let t_press = Instant::now();
        if cue {
            inject::beep_start();
        }
        let mut s = tinyasr::Session::new(&models, &lang, options(&a)).map_err(|e| format!("session: {e}"))?;
        if !hot.is_empty() {
            s.set_context_phrases(&hot.iter().map(|st| st.as_str()).collect::<Vec<_>>(), score);
        }
        let mut pending: Vec<f32> = Vec::new();
        let mut parts: Vec<String> = Vec::new();
        let mut shown = 0usize;
        let mut released = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(packet) => pending.extend(packet),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if inject::held(vk) {
                released = Instant::now();
            }
            while pending.len() >= 1600 {
                let chunk: Vec<f32> = pending.drain(..1600).collect();
                for e in s.push(&chunk) {
                    match e {
                        Event::Commit(w) => parts.push(join(&w)),
                        Event::Replace(w) => parts = vec![join(&w)],
                        Event::Partial { open, tail: pt } => {
                            let t = format!("{} {}", join(&open), join(&pt));
                            let t = t.trim().to_string();
                            if status {
                                emit(true, &format!("#partial {}", t.replace('\n', " ")));
                            } else if t.len() > shown {
                                print!("\r{t}");
                                let _ = std::io::Write::flush(&mut std::io::stdout());
                            }
                            if t.len() > shown {
                                shown = t.len();
                            }
                        }
                        Event::Eou { .. } => {}
                    }
                }
            }
            if released.elapsed() >= Duration::from_millis(tail) {
                break;
            }
            if max_secs > 0.0 && t_press.elapsed().as_secs_f64() > max_secs {
                eprintln!("\n(over {max_secs}s, stopping)");
                break;
            }
        }
        emit(status, "#state thinking");
        for e in s.finish() {
            if let Event::Commit(w) | Event::Replace(w) = e {
                parts.push(join(&w));
            }
        }
        let hold = t_press.elapsed().as_millis() as u64;
        if hold < min_hold {
            emit(status, "#state idle");
            continue; // a tap of the hotkey, not a dictation
        }
        if caps_before != inject::caps_on() {
            inject::toggle_caps(); // the hold flipped Caps Lock - undo it before typing
        }
        let mut text = String::new();
        for p in &parts {
            let p = p.trim();
            if p.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(p);
        }
        if text.is_empty() {
            emit(status, "#state idle");
            continue;
        }
        emit(status, &format!("#text {}", text.replace('\n', " ")));
        if !quiet {
            eprintln!("\n{:.2}s held: {text}", hold as f64 / 1000.0);
        }
        if dry {
            println!("{text}");
            emit(status, "#state idle");
            continue;
        }
        if clip {
            inject::set_clipboard_text(&text).map_err(|e| format!("clipboard: {e}"))?;
            if !quiet {
                eprintln!("(copied - Ctrl+V it into any field)");
            }
            if cue {
                inject::beep_done();
            }
            emit(status, "#state idle");
            continue;
        }
        std::thread::sleep(Duration::from_millis(delay));
        if paste {
            inject::paste_text(&text, !a.has("no-restore")).map_err(|e| format!("paste: {e}"))?;
        } else {
            inject::type_text(&text);
        }
        // Keep a copy on the clipboard too: a spare in case a field swallowed the text.
        if !clip && !paste && !a.has("no-clip") {
            let _ = inject::set_clipboard_text(&text);
            if !quiet {
                eprintln!("(also on the clipboard)");
            }
        }
        if a.has("enter") {
            inject::enter();
        }
        if cue {
            inject::beep_done();
        }
        emit(status, "#state idle");
    }
    // the loop above runs until the process is stopped; capture is released when it exits
    #[allow(unreachable_code)]
    Ok(())
}

#[cfg(windows)]
fn talk_dispatch(models: &Models, a: &Args, hot: &[String], score: f32, quiet: bool) -> Result<(), String> {
    talk_mode(models, a, hot, score, quiet)
}

#[cfg(not(windows))]
fn talk_dispatch(_models: &Models, _a: &Args, _hot: &[String], _score: f32, _quiet: bool) -> Result<(), String> {
    Err("talk mode is Windows-only for now (injection uses Win32 SendInput); mic mode works here".to_string())
}

// ------------------------------------------------------------------ commands

fn run(args: &[String]) -> Result<(), String> {
    let a = Args::parse(args);
    if args.is_empty() || a.rest.is_empty() || a.has("help") {
        println!("{HELP}");
        return Ok(());
    }
    let cmd = a.rest[0].as_str();
    if cmd == "help" {
        println!("{HELP}");
        return Ok(());
    }
    let quiet = a.has("quiet");
    let models = load_models(&a, quiet)?;
    let (hot, score) = a.hotwords();

    match cmd {
        "langs" => {
            for l in models.langs() {
                println!("{l}");
            }
            Ok(())
        }

        "devices" => {
            use cpal::traits::{DeviceTrait, HostTrait};
            let host = cpal::default_host();
            for d in host.input_devices().map_err(|e| format!("{e}"))? {
                match d.default_input_config() {
                    Ok(c) => println!(
                        "{}  {} Hz  {} ch  {:?}",
                        d.name().unwrap_or_else(|_| "?".into()),
                        c.sample_rate().0,
                        c.channels(),
                        c.sample_format()
                    ),
                    Err(e) => println!("{}  (no default config: {e})", d.name().unwrap_or_else(|_| "?".into())),
                }
            }
            Ok(())
        }

        "file" => {
            let path = a.rest.get(1).ok_or("file: give an audio file")?;
            let audio = read_wav(Path::new(path))?;
            let secs = audio.len() as f64 / SR as f64;
            let t = Instant::now();
            let mut tr = tinyasr::Transcription::new(&models, &a.get("lang", "en"), a.num("beam", 4usize))
                .map_err(|e| format!("session: {e}"))?;
            if !hot.is_empty() {
                tr.set_context_phrases(&hot.iter().map(|s| s.as_str()).collect::<Vec<_>>(), score);
            }
            for chunk in audio.chunks(SR as usize) {
                tr.push(chunk);
            }
            tr.finish();
            let mut words: Vec<Word> = Vec::new();
            for piece in tr.by_ref() {
                words.extend(piece);
            }
            let took = t.elapsed().as_secs_f64();
            let text = join(&words);
            if let Some(p) = a.opt.get("txt") {
                std::fs::write(p, format!("{text}\n")).map_err(|e| format!("write {p}: {e}"))?;
            }
            if let Some(p) = a.opt.get("srt") {
                write_srt(&words, Path::new(p))?;
            }
            if let Some(p) = a.opt.get("json") {
                write_json(&words, Path::new(p))?;
            }
            println!("{text}");
            if !quiet {
                eprintln!(
                    "{}s of audio in {:.2}s = {:.1}x realtime, {} words",
                    secs,
                    took,
                    secs / took.max(1e-6),
                    words.len()
                );
            }
            Ok(())
        }

        "mic" => {
            let mut s = tinyasr::Session::new(&models, &a.get("lang", "en"), options(&a)).map_err(|e| format!("session: {e}"))?;
            if !hot.is_empty() {
                s.set_context_phrases(&hot.iter().map(|st| st.as_str()).collect::<Vec<_>>(), score);
            }
            let stop = std::sync::Arc::new(AtomicBool::new(false));
            let limit = a.num("secs", 0f64);
            if limit <= 0.0 {
                std::thread::spawn({
                    let stop = stop.clone();
                    move || {
                        let mut line = String::new();
                        let _ = std::io::stdin().read_line(&mut line);
                        stop.store(true, Ordering::Relaxed);
                    }
                });
            }
            let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(30);
            let stream = mic::open(tx).map_err(|e| format!("microphone: {e}"))?;
            let t0 = Instant::now();
            eprintln!("listening - press Enter to stop");
            let mut done = String::new();
            let mut shown = 0usize;
            let mut pending: Vec<f32> = Vec::new();
            let mut got = 0usize;
            let mut warned = false;
            while !stop.load(Ordering::Relaxed) {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(packet) => {
                        got += packet.len();
                        pending.extend(packet);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if got == 0 && !warned && t0.elapsed().as_secs_f64() > 3.0 {
                            eprintln!("no audio arriving from the microphone - check: loudkey devices");
                            warned = true;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                while pending.len() >= 1600 {
                    let chunk: Vec<f32> = pending.drain(..1600).collect();
                    for e in s.push(&chunk) {
                        match e {
                            Event::Commit(w) => {
                                let line = join(&w);
                                if !line.trim().is_empty() {
                                    println!("{line}");
                                    done.push_str(line.trim());
                                    done.push(' ');
                                }
                                shown = 0;
                            }
                            Event::Replace(w) => {
                                done = join(&w);
                                shown = 0;
                            }
                            Event::Partial { open, tail } => {
                                let t = format!("{} {}", join(&open), join(&tail));
                                let t = t.trim().to_string();
                                if t.len() > shown {
                                    print!("\r{t}");
                                    let _ = std::io::Write::flush(&mut std::io::stdout());
                                    shown = t.len();
                                }
                            }
                            Event::Eou { .. } => {}
                        }
                    }
                }
                if limit > 0.0 && t0.elapsed().as_secs_f64() > limit {
                    break;
                }
            }
            drop(stream);
            if got == 0 {
                eprintln!("mic delivered no audio (device busy or muted?)");
            }
            for e in s.finish() {
                if let Event::Commit(w) | Event::Replace(w) = e {
                    let line = join(&w);
                    if !line.trim().is_empty() && !done.contains(line.trim()) {
                        println!("{line}");
                        done.push_str(line.trim());
                        done.push(' ');
                    }
                }
            }
            if !quiet {
                eprintln!("{}s of speech, {} words", t0.elapsed().as_secs_f64().round(), done.split_whitespace().count());
            }
            Ok(())
        }

        // push-to-talk dictation: hold a key, speak, release -> typed into the focused window
        "talk" => talk_dispatch(&models, &a, &hot, score, quiet),
        other => Err(format!("unknown command {other} - loudkey (no arguments) prints the options")),
    }
}

const HELP: &str = "\
loudkey - local push-to-talk dictation and transcription (Telegram TinyASR: INT4 Zipformer, ~28-38 MB per language pack)

  loudkey langs                      languages the model file knows
  loudkey devices                    input devices for mic mode
  loudkey file  [opts] AUDIO         transcribe a wav (use transcribe.cmd for mp3/mp4/video)
  loudkey mic   [opts]               live dictation, press Enter to stop
  loudkey talk  [opts]               hold a key, speak, release: typed where your focus is
  loudkey talk --demo \"text\"        check that typing into the focused window works

options
  --lang en                the language to recognize (loudkey never guesses)
  --models DIR             models folder (default: a \"models\" folder next to the exe or above it, or $LOUDKEY_MODELS)
  --model FILE             recognizer .tzf        --vad FILE     silero_vad.onnx
  --para FILE              tinypar paragrapher    --no-para      skip paragraphing
  --beam 4                 full-context beam width (1 = greedy, fastest)
  --threads N              worker threads (default: up to 8)
  --context \"a;b;\"         hotwords to bias toward, semicolon separated
  --ctx-score 1.3          strength of that bias
  --txt OUT  --srt OUT  --json OUT   also write the transcript to files
  --secs N                 mic mode: stop after N seconds
  --key rctrl              talk mode hotkey: rctrl, ralt, win, caps, f1..f12, scroll
                           (a quick tap is ignored; Caps Lock also flips caps and can ding)
  --delay 200              talk mode: ms to wait before typing (time to let go of the key)
  --tail 400               talk mode: ms of silence after release before the text is final
  --clip                   talk mode: put the text on the clipboard only (no typing, no focus)
  --no-clip                talk mode: do not also copy the text when it is typed
  --paste                  talk mode: insert with Ctrl+V instead of typing (clipboard restored)
  --enter                  talk mode: press Enter after the text (sends a chat message)
  --beep                   talk mode: play a cue on start and finish (off by default)
  --status                 talk mode: print #ready / #state / #partial / #text lines for a GUI
  --dry                    talk mode: print to the console instead of typing anywhere
  --low-cpu                trade a little accuracy for CPU in live sessions
  --quiet                  no model/timing chatter on stderr
";
