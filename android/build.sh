#!/usr/bin/env bash
# Build the TopoCraft Android APK: the web build (app/web) bundled in a full-screen WebView app.
# Needs the Android SDK (build-tools + a platform) and a JDK; no NDK or Gradle.
#   ANDROID_HOME=... KEYSTORE=path.jks KEYPASS=... ./android/build.sh out.apk
set -euo pipefail
cd "$(dirname "$0")"
OUT="${1:-TopoCraft.apk}"
SDK="${ANDROID_HOME:?set ANDROID_HOME to the Android SDK}"
BT="$SDK/build-tools/$(ls "$SDK/build-tools" | sort -V | tail -1)"
JAR="$SDK/platforms/$(ls "$SDK/platforms" | sort -V | tail -1)/android.jar"
ext() { [ -f "$1.exe" ] && echo "$1.exe" || { [ -f "$1.bat" ] && echo "$1.bat" || echo "$1"; }; }
AAPT2=$(ext "$BT/aapt2"); D8=$(ext "$BT/d8"); ZIPALIGN=$(ext "$BT/zipalign"); APKSIGNER=$(ext "$BT/apksigner")

rm -rf build && mkdir -p build/classes build/assets/web build/res/mipmap-xxxhdpi build/res/mipmap-mdpi
cp -r ../app/web/index.html ../app/web/manifest.json ../app/web/icons ../app/web/pkg build/assets/web/
cp ../app/web/icons/icon-192.png build/res/mipmap-xxxhdpi/ic_launcher.png
cp ../app/web/icons/icon-64.png build/res/mipmap-mdpi/ic_launcher.png

"$AAPT2" compile --dir build/res -o build/res.zip
"$AAPT2" link -o build/base.apk -I "$JAR" --manifest AndroidManifest.xml -R build/res.zip -A build/assets -0 wasm --auto-add-overlay
javac -source 11 -target 11 -nowarn -Xlint:-options -classpath "$JAR" -d build/classes src/app/topocraft/MainActivity.java
"$D8" --release --lib "$JAR" --min-api 26 --output build build/classes/app/topocraft/*.class
python -c "import zipfile; z=zipfile.ZipFile('build/base.apk','a'); z.write('build/classes.dex','classes.dex'); z.close()"
"$ZIPALIGN" -p -f 4 build/base.apk build/aligned.apk
"$APKSIGNER" sign --v4-signing-enabled false --ks "${KEYSTORE:?set KEYSTORE}" --ks-pass "pass:${KEYPASS:?set KEYPASS}" --out "$OUT" build/aligned.apk
"$APKSIGNER" verify "$OUT"
echo "built $OUT"
