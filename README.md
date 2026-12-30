# LoudKey

Hold a key, say what you mean, let go. The words are typed into whatever you were already
typing into. It runs on your own machine, on the CPU, and nothing leaves it except the one
time you download a 37 MB model.

![LoudKey](assets/screenshot.png)

I liked [HushKey](https://github.com/aignermax/hushkey)'s push-to-talk idea but not its weight:
whisper.cpp in a gig and a half of RAM is a strange trade for something that helps you type.
Then Telegram shipped [TinyASR](https://github.com/dkaraush/tinyasr): INT4 Zipformer models,
one file per language group, 37 MB for English, around 65 MB of RAM and roughly 45x realtime
on an 8-thread desktop CPU. So this is a Windows front end for that: microphone capture, a
hotkey, text injection, and the pack download. The recogniser is all upstream, and so are its
accuracy numbers - see their
[benchmark](https://dkaraush.github.io/tinyasr/benchmark.html) (English FLEURS WER 7.8 for
tinyasr, 11.6 for MLKit, 12.1 for Apple dictation). I did not measure accuracy myself; what I
measured is speed, RAM and download size, and those are the numbers above.

## Set it up (Windows)

The [releases](https://github.com/umarmuzammil/loudkey/releases) page has
`loudkey-0.1.0-windows-x64.zip`, a portable build. Unzip it anywhere, run
`scripts\get_model.cmd` once (the 37 MB English pack), then `gui.cmd`. No Rust involved.

To build it yourself instead:

```bat
git clone https://github.com/umarmuzammil/loudkey
cd loudkey
scripts\get_model.cmd      :: English pack + VAD + paragrapher, 37 MB, into models\
build.cmd                  :: cargo build --release, then bin\loudkey.exe
gui.cmd                    :: the window
```

Building needs [rustup](https://rustup.rs) (Rust 1.85 or newer, MSVC toolchain). ffmpeg is only
needed by `transcribe.cmd`, which uses it to convert mp3/mp4/mkv to wav first.

## Dictate

There are two ways to run it; both are the same `talk` mode underneath.

**The window** (`gui.cmd`) is the one you leave running. A state line with a small dot -
ready, listening, writing it down - a hotkey picker with ten keys, checkboxes for the
switches, and a box that shows what it produced. Closing the window hides it to the tray, so
it keeps listening; right-click the tray icon for the menu, double-click to open it again,
Quit to stop. Windows 11 parks new tray icons under the little chevron.
`gui.cmd --NoStart` opens it without starting to listen, which is what you want in the
Startup folder (`Win+R`, then `shell:startup`).

**The console** (`talk.cmd`) is the same thing with no window:

```
talk.cmd                hold Right Ctrl, speak, release -> typed where your focus is
talk.cmd --clip         text goes to the clipboard only, you paste it yourself
talk.cmd --paste        it sends Ctrl+V for you and puts your clipboard back afterwards
talk.cmd --enter        presses Enter after the text, so a chat message sends
talk.cmd --key f10      a different hotkey
talk.cmd --dry          prints in the console instead of touching anything. good first test
talk.cmd --beep         sound at the start and the end of a press (off by default)
```

Keys you can push: `rctrl` (default), `lctrl`, `ralt`, `lalt`, `rwin`, `lwin`, `apps`,
`caps`, `insert`, `pause`, `scroll`, `f1`..`f12`. Right-hand modifiers are the nicest: nothing
toggles and Windows makes no noise. Caps Lock flips the caps state and LoudKey flips it back,
but Windows may still beep. A press shorter than `--min-hold 300` ms counts as a normal key
press rather than a dictation, which is what lets you keep using the key for its old job.

Text goes to **the window that has focus when you release the key**, so click into the field
first, or use `--clip`. When it types, a copy also lands on the clipboard (`--no-clip` to
turn that off) because the typing sometimes lands somewhere you did not intend.

Other knobs: `--delay 200` ms before injecting, so your finger is off the modifier before the
text starts; `--tail 400` ms of silence after you release before the text is final;
`--max-secs 60` per press; `--context "pi;ComfyUI"` to bias the decoder toward words you
actually use; `--beam 4` (default) or `--beam 1` for greedy; `--low-cpu` on weak hardware.

## Transcribe a file

```
transcribe.cmd clip.mp4
transcribe.cmd talk.mp3 --txt talk.txt --srt talk.srt --json words.json
transcribe.cmd talk.wav --context "ComfyUI;pi" --beam 4
```

Drop an audio or video file on the `transcribe.cmd` icon, or run it and it will ask. ffmpeg
converts to 16 kHz mono wav, then `bin\loudkey.exe file` does the rest.

## Dictate into a console

```
dictate.cmd                    press Enter to stop
dictate.cmd --beam 1 --low-cpu fastest live mode, a little less accurate
```

## The CLI directly

```
bin\loudkey.exe langs                languages in the installed pack
bin\loudkey.exe devices              input devices mic and talk modes can see
bin\loudkey.exe file in.wav --lang en
bin\loudkey.exe talk --key f10 --enter
bin\loudkey.exe talk --demo "check"  types a fixed sentence, to test injection
bin\loudkey.exe --help
```

Double-clicking `loudkey.exe` prints help and closes. It is a command line tool; the `.cmd`
files are what pass it the subcommand.

## Languages

`--lang` picks the language; LoudKey never guesses it. One pack carries several languages:

```
scripts\get_model.cmd en     English (en-es-it-pt.tzf)
scripts\get_model.cmd hi     Hindi, Marathi, Urdu (hi-mr-ur.tzf)
transcribe.cmd clip.mp4 --lang hi
```

Packs: `am ar be bg-sr-hr-bs-sl-mk bn el en-es-it-pt en-fa en-km en-ru-uk fa fr-de
gu-bn-pa-si-or-as he hi-mr-ur hu-fi-et id-ms ja ka-hy kk-ky ko ku lt-lv mn my
nl-sv-no-da-is-af pl-cs-sk ro-sq ta-te-kn-ml tg th-lo tk tr-az tt-ba uz vi yue`.
The list lives at <https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models>.

Models are not in git. They go in `models\`, which LoudKey finds by walking up from the exe,
or wherever `LOUDKEY_MODELS` / `--models DIR` points.

## How it works

`cpal` captures the default input device, downmixes to mono and resamples to 16 kHz inside
the audio callback. Silero VAD cuts speech out of the stream, the INT4 Zipformer decodes it,
partial results stream out as you speak, and `tinypar` adds punctuation and paragraphs for
`--txt`. Each key press gets a fresh streaming session; the microphone stays open the whole
time, so there is no per-utterance device latency.

Text is injected with `SendInput` and `VK_PACKET`, which pushes UTF-16 code units: keyboard
layout and IME settings stop mattering, and emoji get their surrogate pairs flagged. The
clipboard is only touched when you ask for `--clip` or `--paste`.

The GUI is PowerShell and WinForms (`gui.ps1`), one file, no dependencies beyond what is in
Windows. It starts `bin\loudkey.exe talk --status` as a child and reads its state lines back.
The reader threads are compiled C# via `Add-Type`, because a PowerShell event handler that
runs off the UI thread will take the whole process down.

The recogniser is vendored under `third_party/tinyasr` rather than pulled as a `git = ...`
dependency on purpose: upstream's history carries model blobs, about 900 MB, which would dwarf
the 37 MB model you actually download. `third_party/tinyasr/VENDOR.md` records the commit and
how to refresh it.

## When it misbehaves

| symptom | what to do |
|---|---|
| text landed in the wrong window | focus is read when you release; click into the field first, or use `--clip` |
| a field ignores the text | `--paste`, or `--clip` and paste it yourself |
| nothing gets typed anywhere | `bin\loudkey.exe talk --demo "check"`. if that fails too, the target window is elevated and LoudKey needs an elevated console |
| no audio from the microphone | `bin\loudkey.exe devices`; check Windows mic privacy, mute, and whether another app has the device |
| it dings while you dictate | don't use `--key caps`; right-hand modifiers are silent |
| words appear when nobody speaks | beam search is not a gate: `--beam 1`, or turn the mic gain down |
| model file not found | `scripts\get_model.cmd` |
| two dictation tools at once | only one can hold the microphone |

Numbers come out as words ("sixty"), uncommon proper nouns sometimes need `--context`, and a
very quiet room can still produce a stray word.

## Repo layout

```
src/main.rs            argument parsing, wav reader, file / mic / talk commands
src/mic.rs             cpal capture: mono downmix and resample to 16 kHz
src/inject.rs          hotkey polling and text injection (Windows)
build.rs               icon and version info for the exe
gui.ps1 gui.cmd        the window and tray
assets/                icons, including the ones the tray and title bar use
scripts/get_model.py   downloads and unpacks model packs into models\
talk.cmd dictate.cmd transcribe.cmd build.cmd
models/                downloaded packs, git-ignored
```

## Credit and licence

- Speech recognition: [tinyasr](https://github.com/dkaraush/tinyasr) by Denis Karaush
  (Apache-2.0), running [Telegram's TinyASR models](https://huggingface.co/TelegramMessenger/TinyASR)
  (Apache-2.0), plus Silero VAD.
- Microphone glyph: `ic_fluent_mic_24_filled` from
  [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT,
  (c) Microsoft). See `assets/ATTRIBUTION.md`.
- This front end: Apache-2.0, see `LICENSE`.
