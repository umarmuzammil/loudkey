# Vendored tinyasr library

Unmodified source copy of <https://github.com/dkaraush/tinyasr> at commit `c2e03f2`
(fetched 2026-12-30), license **Apache-2.0** - see `LICENSE`, upstream README in `README.md`
and their benchmarks at <https://dkaraush.github.io/tinyasr/benchmark.html>.

Only the library is kept: `src/`, `include/`, `Cargo.toml`, `LICENSE`, `README.md`,
`benchmark.svg` (about 0.9 MB). Upstream's `benchmark.html` (1.2 MB of generated results page)
is omitted - the numbers are quoted in LoudKey's README and the page itself lives at
<https://dkaraush.github.io/tinyasr/benchmark.html>.
Upstream's git history also carries model
blobs - roughly 900 MB - which is why this is vendored with a path dependency instead of a
`git = ...` dependency: a git dependency would make every user download 900 MB to build a tool
whose model is 37 MB.

Do not edit these files here. To refresh:

```
git clone --filter=blob:none --sparse https://github.com/dkaraush/tinyasr
cd tinyasr
git sparse-checkout set src include Cargo.toml LICENSE README.md benchmark.svg
# then replace this folder's contents (keep VENDOR.md) and note the new commit hash above
```

Models are not part of this copy - `scripts/get_model.py` downloads them from
<https://huggingface.co/TelegramMessenger/TinyASR>.
