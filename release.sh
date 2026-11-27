#!/usr/bin/env bash
# Build every TopoCraft release artifact into released/v$VERSION:
#   Windows zip, web zip (+ docs/app for GitHub Pages), Android APK.
# Android signing: KEYSTORE=... KEYPASS=... (skipped when unset). ANDROID_HOME must point at the SDK.
set -euo pipefail
cd "$(dirname "$0")"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
OUT="released/v$VERSION"
mkdir -p "$OUT"

echo "== tests"
(cd app && cargo test --release --quiet)

echo "== desktop"
(cd app && cargo build --release --quiet)

echo "== web"
(cd app && wasm-pack build --target web --release --no-typescript --no-pack --out-dir web/pkg --out-name topocraft >/dev/null && rm -f web/pkg/.gitignore)
rm -rf docs/app && mkdir -p docs/app
cp -r app/web/index.html app/web/manifest.json app/web/sw.js app/web/icons app/web/pkg docs/app/
touch docs/.nojekyll

echo "== packages"
python - "$OUT" "$VERSION" <<'PY'
import sys, zipfile, os
out, ver = sys.argv[1], sys.argv[2]
readme = f"""TopoCraft {ver}

Sculpt, retopologize, unwrap, bake and texture-paint 3D models.

Run topocraft.exe (Windows 10/11, 64-bit, DirectX 12 or Vulkan graphics).
Right-drag to orbit, wheel to zoom, tools on the left, settings on the right.
Hover any button to see what it does. Drop FBX, OBJ, STL or .topocraft files on the window.
"""
with zipfile.ZipFile(f"{out}/TopoCraft-v{ver}-windows-x64.zip", "w", zipfile.ZIP_DEFLATED) as z:
    z.write("app/target/release/topocraft.exe", f"TopoCraft-v{ver}/topocraft.exe")
    z.writestr(f"TopoCraft-v{ver}/README.txt", readme)
with zipfile.ZipFile(f"{out}/TopoCraft-v{ver}-web.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for root, _, files in os.walk("docs/app"):
        for f in files:
            p = os.path.join(root, f)
            z.write(p, os.path.join(f"TopoCraft-v{ver}-web", os.path.relpath(p, "docs/app")))
PY

if [ -n "${KEYSTORE:-}" ] && [ -n "${ANDROID_HOME:-}" ]; then
  echo "== android"
  bash android/build.sh "$PWD/$OUT/TopoCraft-v$VERSION-android.apk" >/dev/null
fi
ls -la "$OUT"
