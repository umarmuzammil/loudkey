# LoudKey

**Hold a key, speak, release: the words appear where your cursor already is.**

LoudKey is local push-to-talk dictation and file transcription for Windows, built on
[TinyASR](https://github.com/dkaraush/tinyasr) — Telegram's on-device INT4 Zipformer models.
The English pack is **37 MB**, it runs in about **65 MB of RAM on CPU**, roughly **45x faster
than realtime**, and never sends audio anywhere. If whisper-based dictation feels heavy for a
typing aid, this is the light version of the same idea.

```
talk.cmd                    # hold Right Ctrl, talk, release -> text at your cursor
gui.cmd                     # same thing, but a window you can leave open
transcribe.cmd clip.mp4     # mp3 / m4a / mp4 / mkv / wav -> transcript on stdout
```

*The name is an affectionate nod to [HushKey](https://github.com/aignermax/hushkey), the
whisper.cpp dictation tool this replaces for me. Not affiliated with either project.*

## What you get

| | LoudKey |
|---|---|
| Model download | 37 MB (English, one file), 28-38 MB per other language pack |
| Languages | 75, chosen with `--lang`, no auto-detection |
| RAM while listening | ~65 MB |
| Speed | ~45x realtime on an 8-thread desktop CPU (upstream reports ~48x on a phone) |
| GPU | none needed, pure CPU |
| Network | only the one-time model download from Hugging Face |
| Injection | typed as Unicode (layout independent), or Ctrl+V, or clipboard only |
| Platform | Windows today; `file` and `mic` modes compile elsewhere, injection is Win32 |

Accuracy is TinyASR's own numbers, not mine: see the
[full benchmark](https://dkaraush.github.io/tinyasr/benchmark.html) - e.g. English FLEURS WER
7.8 (tinyasr) vs 11.6 (MLKit) vs 12.1 (Apple dictation), Hindi FLEURS WER 10.4 vs 26.5 (MLKit).

## Install (Windows)

```bat
git clone https://github.com/umarmuzammil/loudkey
cd loudkey
scripts\get_model.cmd          :: 37 MB English pack + VAD + paragrapher -> models\
build.cmd                      :: cargo build --release, then bin\loudkey.exe
talk.cmd                       :: hold Right Ctrl, speak, release
```

Requirements: [rustup](https://rustup.rs) (Rust 1.85+, MSVC toolchain) and ffmpeg on `PATH`
(only `transcribe.cmd` needs it; the exe itself reads wav and raw mic audio).

## Use

### Dictate into any app

```
talk.cmd                       hold Right Ctrl, speak, release -> typed into the focused window
talk.cmd --clip                release -> text goes to the clipboard; Ctrl+V it yourself
talk.cmd --paste               it sends Ctrl+V for you, then puts your clipboard back
talk.cmd --enter               presses Enter after the text (sends a chat message)
talk.cmd --key caps            a different hotkey, see below
talk.cmd --dry                 prints in the console instead of touching anything - safe to test
```

The text always goes to **the window that holds focus when you release the key**. If the
console you launched `talk.cmd` from is focused, that is where it lands - click into the field
you want first, or use `--clip`. When it types, it also leaves a copy on the clipboard
(`--no-clip` to stop that).

Hotkeys: `rctrl` (default), `lctrl`, `ralt`, `lalt`, `rwin`, `lwin`, `apps`, `caps`, `insert`,
`pause`, `scroll`, `f1`..`f12`. Prefer a right-hand modifier: nothing toggles and Windows makes
no sound. Caps Lock also flips the caps state (LoudKey undoes it) and Windows may beep about it.
A tap shorter than `--min-hold 300` ms counts as a normal key press, not a dictation.

Other knobs: `--delay 200` (ms before injecting, time to let go of the key), `--tail 400`
(ms of silence after release before the text is final), `--max-secs 60`,
`--context "pi;ComfyUI"` to bias toward your own words, `--low-cpu` on weak hardware.

### Transcribe a file

```
transcribe.cmd clip.mp4
transcribe.cmd talk.mp3 --txt talk.txt --srt talk.srt --json words.json
transcribe.cmd talk.wav --context "ComfyUI;llama.cpp" --beam 4
```

### Live dictation to the console

```
dictate.cmd                    Enter stops it
dictate.cmd --beam 1 --low-cpu fastest live mode
```

### A window you can leave open

```
gui.cmd
```

A small dark window: a state line (ready / listening / writing it down), a picker for the ten
hotkeys, checkboxes for the switches above, and a box with the text it produced. Closing the
window hides it to the tray - right-click the tray icon for the menu, double-click to open it
again, Quit to stop. `gui.cmd --NoStart` opens it without starting to listen; put a shortcut to
it in the Startup folder (`Win+R`, `shell:startup`) and it is ready when you log in.

The window is PowerShell and WinForms (`gui.ps1`), wrapping the same `talk` mode: no extra
dependencies, and `bin\loudkey.exe` stays a plain command line tool.

### The CLI directly

```
bin\loudkey.exe langs                      languages in the installed pack
bin\loudkey.exe devices                    input devices mic/talk modes can see
bin\loudkey.exe file in.wav --lang en
bin\loudkey.exe talk --key f10 --enter
bin\loudkey.exe --help
```

## Languages

One pack can carry several languages; `--lang` picks which one to recognise. LoudKey never
guesses the language.

```
scripts\get_model.cmd en            English (en-es-it-pt.tzf)
scripts\get_model.cmd hi            Hindi/Marathi/Urdu (hi-mr-ur.tzf)
transcribe.cmd clip.mp4 --lang hi
```

Pack names: `am ar be bg-sr-hr-bs-sl-mk bn el en-es-it-pt en-fa en-km en-ru-uk fa fr-de
gu-bn-pa-si-or-as he hi-mr-ur hu-fi-et id-ms ja ka-hy kk-ky ko ku lt-lv mn my
nl-sv-no-da-is-af pl-cs-sk ro-sq ta-te-kn-ml tg th-lo tk tr-az tt-ba uz vi yue`.
Full list: <https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models>

## How it works

`cpal` captures the default microphone, downmixes to mono and resamples to 16 kHz inside the
audio callback. Silero VAD segments speech, the INT4 Zipformer decodes it (beam 4 by default,
greedy with `--beam 1`), partial results stream out, and `tinypar` adds punctuation and
paragraphs for `--txt`. Each key press gets a fresh streaming `Session`; the microphone stream
stays open for the whole run.

Injection is `SendInput` with `VK_PACKET` (UTF-16 code units, so keyboard layout and IME
settings do not matter), with `VK_PACKET` surrogate pairs flagged for emoji. Text never goes
through the clipboard unless you ask for `--paste`/`--clip`.

## Troubleshooting

| symptom | fix |
|---|---|
| text lands in the wrong window | focus is read at release time; click into the field first, or use `--clip` |
| a field ignores the text | `--paste`, or `--clip` + Ctrl+V yourself |
| nothing seems to be typed at all | `bin\loudkey.exe talk --demo "check"` types a fixed sentence into the focused window. If that fails too, the target window is elevated (run LoudKey from an elevated console) or focus is elsewhere |
| `no audio arriving from the microphone` | `bin\loudkey.exe devices`; check Windows mic privacy, muted input, device busy |
| dings while dictating | do not use `--key caps`; right-hand modifiers are silent |
| words appear when nobody speaks | it is a beam search, not a gate: `--beam 1`, or lower mic gain |
| `model file not found` | `scripts\get_model.cmd` (the packs are not in git, they are on Hugging Face) |
| two dictation tools running | only one can hold the microphone; quit the other one |
| double-clicking `loudkey.exe` shows help and closes | it is a command line tool: run `talk.cmd` / `gui.cmd`, or a shortcut that passes `talk` |

Numbers come back as words ("sixty"), proper nouns may need `--context`, and quiet rooms can
produce a stray word or two.

## Repo layout

```
Cargo.toml            the CLI crate
src/main.rs           argument parsing, wav reader, file / mic / talk commands
src/mic.rs            cpal capture: mono downmix + resample to 16 kHz
src/inject.rs         hotkey polling and text injection (Windows)
third_party/tinyasr/  the recogniser library, vendored unmodified (see VENDOR.md there)
scripts/get_model.py  downloads and unpacks the model packs into models\
scripts/get_model.cmd Windows wrapper for the above
talk.cmd dictate.cmd transcribe.cmd build.cmd
gui.cmd gui.ps1         the window and tray front end
assets/                 icons (see assets/ATTRIBUTION.md)
models/               downloaded packs, git-ignored; found by walking up from the exe
```

Set `LOUDKEY_MODELS` to point somewhere else, or pass `--models DIR`.

The library is vendored rather than pulled as a `git = ...` dependency on purpose: upstream's
history also carries model blobs (~900 MB), so a git dependency would make you download 900 MB
to build a tool whose model is 37 MB. `third_party/tinyasr/VENDOR.md` records the commit and how
to refresh it.

## Credits and license

- Speech recognition: [tinyasr](https://github.com/dkaraush/tinyasr) by Denis Karaush
  (Apache-2.0), running [Telegram's TinyASR models](https://huggingface.co/TelegramMessenger/TinyASR)
  (Apache-2.0), plus Silero VAD.
- This CLI: Apache-2.0, see `LICENSE`. Upstream model benchmarks:
  <https://dkaraush.github.io/tinyasr/benchmark.html>
- Microphone icon: Fluent UI System Icons (MIT), see `assets/ATTRIBUTION.md`.
