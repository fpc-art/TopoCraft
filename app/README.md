# TopoCraft — app source

The Rust crate behind TopoCraft (desktop and web). See the [main README](../README.md) for features,
controls and build instructions.

```bash
cargo run --release      # desktop
cargo test --release     # tests
wasm-pack build --target web --release --no-typescript --no-pack --out-dir web/pkg --out-name topocraft
```

`web/` holds the web shell (page, offline service worker, manifest, icons) and, after a web build,
`web/pkg/`. `assets/bat.topocraft` is the startup project (rebuild it with `--make-demo`).
