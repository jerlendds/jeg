#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
./native.sh
./deps.sh
sdk="${ANDROID_HOME:?Set ANDROID_HOME}"
tools="$sdk/build-tools/35.0.0"
jar="$sdk/platforms/android-34/android.jar"
out=$(mktemp -d "$PWD/target/apk.XXXXXX")
trap 'rm -rf "$out"' EXIT
mkdir -p "$out/lib/arm64-v8a" "$out/java"
mkdir "$out/assets"
cp view.js "$out/assets/"
bash terminal-sources.sh "$out"
cp -R licenses "$out/assets/"
cp "$out/LICENSE.md" "$out/assets/licenses/Termux.md"
for license in LICENSE.txt LICENSE.JZlib.txt LICENSE.jBCrypt.txt; do
    unzip -p target/jsch.jar "META-INF/$license" > "$out/assets/licenses/JSch.$license"
done
emulator="$out/terminal-emulator/src/main"
view="$out/terminal-view/src/main"
"$tools/aapt2" compile --dir res -o "$out/icons.zip"
"$tools/aapt2" compile --dir "$view/res" -o "$out/terminal.zip"
"$tools/aapt2" link -A "$out/assets" -I "$jar" --manifest AndroidManifest.xml -o "$out/base.apk" \
    --java "$out" --extra-packages com.termux.view "$out/icons.zip" "$out/terminal.zip"
mapfile -d '' sources < <(find "$emulator/java" "$view/java" -name '*.java' -print0)
javac --release 17 -encoding UTF-8 -classpath "$jar:target/jsch.jar:target/zxing.jar:target/annotation.jar" -d "$out/java" \
    upstream/src/android/java/dev/gpui/mobile/{GpuiInputActivity,GpuiPlatformView}.java java/*.java "${sources[@]}" \
    "$out/dev/jeg/mobile/R.java" "$out/com/termux/view/R.java"
mapfile -d '' classes < <(find "$out/java" -name '*.class' -print0)
"$tools/d8" --min-api 26 --lib "$jar" --classpath target/annotation.jar --output "$out" "${classes[@]}" target/jsch.jar target/zxing.jar

ndk="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
"$ndk/aarch64-linux-android26-clang" -fPIC -shared -O2 -Wl,-z,max-page-size=16384 \
    -Wl,-soname,libtermux.so -o "$out/lib/arm64-v8a/libtermux.so" "$emulator/jni/termux.c"
"$ndk/llvm-strip" \
    -o "$out/lib/arm64-v8a/libjeg_mobile.so" target/aarch64-linux-android/debug/libjeg_mobile.so
(cd "$out" && zip -q base.apk classes.dex lib/arm64-v8a/*.so)
"$tools/zipalign" -f 4 "$out/base.apk" "$out/aligned.apk"
if [[ ! -f target/debug.jks ]]; then
    keytool -genkeypair -keystore target/debug.jks -storepass android -keypass android \
        -alias debug -keyalg RSA -validity 3650 -dname "CN=Jeg Local Debug"
fi
chmod 600 target/debug.jks
apk=target/jeg.apk
"$tools/apksigner" sign --ks target/debug.jks --ks-pass pass:android --out "$apk" "$out/aligned.apk"
"$tools/apksigner" verify --verbose "$apk"
printf 'Jeg APK: %s\n' "$PWD/$apk"
