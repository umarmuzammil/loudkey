# LoudKey

Hold a key, say what you mean, release. The words get typed into whatever you were typing
into. Local, on the CPU, in real time, in about 65 MB of RAM.

![LoudKey](assets/screenshot.png)

Speech recognition is Telegram's [TinyASR](https://github.com/dkaraush/tinyasr): INT4
Zipformer models, 37 MB for English. That footprint is the point. Realtime dictation you can
leave running all day. Their
[benchmark](https://dkaraush.github.io/tinyasr/benchmark.html) has the accuracy numbers.

## Windows

Download `loudkey-0.1.0-windows-x64.zip` from the
[releases](https://github.com/umarmuzammil/loudkey/releases) page, unzip it anywhere, then:

```bat
scripts\get_model.cmd      :: once: pulls the 37 MB English pack into models\
gui.cmd                    :: the window
```

The same zip is on [Hugging Face](https://huggingface.co/UmarML/loudkey) if you'd rather have
it there.

To build it yourself instead ([rustup](https://rustup.rs), MSVC toolchain):

```bat
git clone https://github.com/umarmuzammil/loudkey
cd loudkey
scripts\get_model.cmd
build.cmd                  :: cargo build --release -> bin\loudkey.exe
```

## The window

`gui.cmd` is the one you leave running. A state dot - ready, listening, writing it down - a
hotkey picker, checkboxes for the switches, and a box showing what it produced. Closing the
window hides it to the tray and it keeps listening; right-click the tray icon for Quit.
Windows 11 parks new tray icons under the little chevron. `gui.cmd --NoStart` opens it without
starting to listen, which is what you want in the Startup folder (`Win+R`, `shell:startup`).

## Console

```
talk.cmd                hold Right Ctrl, speak, release -> typed into the focused window
talk.cmd --clip         clipboard only, you paste it yourself
talk.cmd --paste        sends Ctrl+V for you, then puts your clipboard back
talk.cmd --enter        presses Enter after the text, so a chat message sends
talk.cmd --dry          prints in the console instead of typing. good first test
dictate.cmd             free-running dictation into the console, Enter to stop
transcribe.cmd clip.mp4 --txt out.txt --srt out.srt
```

Keys you can push: `rctrl` (default), `lctrl`, `ralt`, `lalt`, `rwin`, `lwin`, `apps`, `caps`,
`insert`, `pause`, `scroll`, `f1`..`f12`. Right-hand modifiers are the nice ones: nothing
toggles and Windows stays quiet. A press shorter than `--min-hold 300` ms counts as a normal
key press, which is what lets you keep using the key for its old job.

Other knobs: `--no-clip`, `--beep`, `--delay 200`, `--tail 400`, `--max-secs 60`, `--beam 4`
or `1`, `--low-cpu`, `--context "pi;ComfyUI"`, `--lang hi`. `bin\loudkey.exe --help` covers
everything, along with `langs`, `devices` and `file`. ffmpeg is only used by `transcribe.cmd`,
which converts mp3/mp4/mkv to wav first.

## Languages

`--lang` is never guessed. One pack carries several languages:

```
scripts\get_model.cmd en          English (en-es-it-pt.tzf)
transcribe.cmd clip.mp4 --lang hi
```

Packs cover am, ar, en, fa, fr-de, he, hi-mr-ur, ja, ko, nl-sv-no-da-is-af, pl-cs-sk, ta-te-kn-ml,
th, tr-az, vi, yue and more; the full list is at
<https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models>. Models are not in git, they
go in `models\`, or wherever `LOUDKEY_MODELS` / `--models DIR` points.

## Small print

- Text lands in whichever window has focus when you release, so click the field first, or use
  `--clip`.
- A field that ignores injected text: `--paste`.
- Nothing typed anywhere: `bin\loudkey.exe talk --demo "check"`. If that fails too, the target
  app is elevated and LoudKey needs an elevated console.
- No audio: `bin\loudkey.exe devices`, then Windows mic privacy, mute, and whether another app
  already holds the device - only one dictation tool can use the microphone.
- Numbers come out as words, uncommon proper nouns want `--context`, and a very quiet room can
  still produce a stray word at `--beam 4`.

## Credit

The recogniser is vendored under `third_party/tinyasr` instead of pulled as a dependency
because upstream's git history carries model blobs, about 900 MB. Mic glyph from
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT, (c)
Microsoft); see `assets/ATTRIBUTION.md`. This front end is Apache-2.0, see `LICENSE`.
