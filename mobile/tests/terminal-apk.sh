#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
./deps.sh
sdk="${ANDROID_HOME:?Set ANDROID_HOME}"
tools="$sdk/build-tools/35.0.0"
jar="$sdk/platforms/android-34/android.jar"
out=$(mktemp -d "$PWD/target/terminal-tests.XXXXXX")
trap 'rm -rf "$out"' EXIT
bash terminal-sources.sh "$out"
mkdir -p "$out/classes"
cat >"$out/AndroidManifest.xml" <<'MANIFEST'
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.jeg.mobile.tests">
    <uses-sdk android:minSdkVersion="26" android:targetSdkVersion="34"/>
    <instrumentation android:name=".TerminalUi" android:targetPackage="dev.jeg.mobile"/>
    <application android:testOnly="true"/>
</manifest>
MANIFEST
"$tools/aapt2" compile --dir "$out/terminal-view/src/main/res" -o "$out/terminal.zip"
"$tools/aapt2" link -I "$jar" --manifest "$out/AndroidManifest.xml" -o "$out/tests.apk" \
    --java "$out" --extra-packages com.termux.view "$out/terminal.zip"
mapfile -d '' sources < <(find "$out/terminal-emulator/src/main/java" "$out/terminal-view/src/main/java" -name '*.java' -print0)
javac --release 17 -encoding UTF-8 -classpath "$jar:target/annotation.jar" -d "$out/classes" \
    java/TerminalSession.java "${sources[@]}" "$out/com/termux/view/R.java" tests/TerminalUi.java
"$tools/d8" --min-api 26 --lib "$jar" --classpath "$out/classes" --output "$out" "$out"/classes/dev/jeg/mobile/tests/*.class
(cd "$out" && zip -q tests.apk classes.dex)
"$tools/zipalign" -f 4 "$out/tests.apk" "$out/aligned.apk"
"$tools/apksigner" sign --ks target/debug.jks --ks-pass pass:android --out target/terminal-tests.apk "$out/aligned.apk"
