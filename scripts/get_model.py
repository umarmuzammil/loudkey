"""Fetch TinyASR language packs (and the helper models) into the models folder.

Nothing is committed to git: the packs are downloaded from Hugging Face into models/ next to
this repository. The HF repo stores them gzipped; they are written out uncompressed, which is
what tinyasr reads (.tzf / .onnx / .tpar).

  get_model.cmd                 english pack + vad + paragrapher (the default set)
  get_model.cmd en hi-mr-ur     add the hindi/marathi/urdu pack; also fetches tinylid,
                                the language guesser you need once two packs are installed

Pack names - one file holds several languages, --lang picks one of them:
  am  ar  be  bg-sr-hr-bs-sl-mk  bn  el  en-es-it-pt  en-fa  en-km  en-ru-uk  fa  fr-de
  gu-bn-pa-si-or-as  he  hi-mr-ur  hu-fi-et  id-ms  ja  ka-hy  kk-ky  ko  ku  lt-lv  mn  my
  nl-sv-no-da-is-af  pl-cs-sk  ro-sq  ta-te-kn-ml  tg  th-lo  tk  tr-az  tt-ba  uz  vi  yue
Full list: https://huggingface.co/TelegramMessenger/TinyASR/tree/main/models
"""
import gzip
import os
import sys
import urllib.request

BASE = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/"
HERE = os.path.dirname(os.path.abspath(__file__))
MODELS = os.path.normpath(os.path.join(HERE, "..", "models"))
HELPERS = ["silero_vad.onnx", "tinypar.tpar"]
# the plain code for the western pack that carries English
PACK = {"en": "en-es-it-pt", "es": "en-es-it-pt", "it": "en-es-it-pt", "pt": "en-es-it-pt",
        "ru": "en-ru-uk", "uk": "en-ru-uk", "hi": "hi-mr-ur", "ur": "hi-mr-ur", "mr": "hi-mr-ur"}


def fetch(name):
    dst = os.path.join(MODELS, name)
    if os.path.exists(dst) and os.path.getsize(dst) > 1024:
        print("have     %-24s %.1f MB" % (name, os.path.getsize(dst) / 1e6))
        return
    print("get      %s.gz" % url_name(name))
    data = gzip.decompress(urllib.request.urlopen(BASE + name + ".gz", timeout=180).read())
    tmp = dst + ".part"
    with open(tmp, "wb") as f:
        f.write(data)
    os.replace(tmp, dst)
    print("saved    %-24s %.1f MB" % (name, len(data) / 1e6))


def url_name(name):
    return BASE[:-1] + "/" + name


def main():
    asked = [a.lower() for a in sys.argv[1:] if not a.startswith("-")]
    if "--help" in sys.argv or "-h" in sys.argv:
        print(__doc__)
        return 1
    packs = [PACK.get(a, a) for a in asked] or ["en-es-it-pt"]
    packs = list(dict.fromkeys(packs))
    os.makedirs(MODELS, exist_ok=True)
    for p in packs:
        fetch(p + ".tzf")
    for h in HELPERS:
        fetch(h)
    if len(packs) > 1:
        fetch("tinylid.bin")  # language guessing: only useful with more than one pack installed
    print("\nmodels in %s:" % MODELS)
    for f in sorted(os.listdir(MODELS)):
        if not f.endswith(".part"):
            print("  %-24s %.1f MB" % (f, os.path.getsize(os.path.join(MODELS, f)) / 1e6))
    print("\ncheck:  bin\\loudkey.exe langs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
