#!/bin/sh
# Запуск из корня проекта через sh tools/build-android.sh.
# Каталог артефактов и пути к ключу передаются оператором.
set -eu
umask 077
: "${ZR_TARGET_DIR:?Нужен приватный каталог Cargo}"
: "${ZR_PACKAGE_DIR:?Нужен новый каталог упаковки}"
: "${ZR_SIGN_KEY:?Укажите путь к ключу}"
: "${ZR_SIGN_PASS:?Укажите путь к файлу пароля}"
: "${ZR_SIGN_ALIAS:?Укажите псевдоним ключа}"
mkdir -p build
mkdir "$ZR_PACKAGE_DIR"
cargo build --target aarch64-linux-android --locked --offline -j1 --target-dir "$ZR_TARGET_DIR"
cp build/link.d "$ZR_PACKAGE_DIR/link.d"
mkdir -p "$ZR_PACKAGE_DIR/assets/fonts" "$ZR_PACKAGE_DIR/assets/licenses"
cp assets/fonts/JetBrainsMono-Regular.ttf assets/fonts/JetBrainsMono-SemiBold.ttf assets/fonts/OFL.txt "$ZR_PACKAGE_DIR/assets/fonts/"
cp licenses/RallyNVX/LICENSE "$ZR_PACKAGE_DIR/assets/licenses/RallyNVX-LICENSE.txt"
cp licenses/RallyNVX/README.md "$ZR_PACKAGE_DIR/assets/licenses/RallyNVX-Attribution.md"
aapt2 link -I /system/framework/framework-res.apk --manifest AndroidManifest.xml -o "$ZR_PACKAGE_DIR/base.apk"
mkdir -p "$ZR_PACKAGE_DIR/lib/arm64-v8a"
cp "$ZR_TARGET_DIR/aarch64-linux-android/debug/libgame.so" "$ZR_PACKAGE_DIR/lib/arm64-v8a/libgame.so"
cd "$ZR_PACKAGE_DIR"
zip -0 -X base.apk lib/arm64-v8a/libgame.so
zip -X base.apk assets/fonts/JetBrainsMono-Regular.ttf assets/fonts/JetBrainsMono-SemiBold.ttf assets/fonts/OFL.txt \
    assets/licenses/RallyNVX-LICENSE.txt assets/licenses/RallyNVX-Attribution.md
zipalign -P 16 -v 4 base.apk aligned.apk
apksigner sign --ks "$ZR_SIGN_KEY" --ks-key-alias "$ZR_SIGN_ALIAS" --ks-pass "file:$ZR_SIGN_PASS" \
    --v4-signing-enabled false --out signed.apk aligned.apk
apksigner verify --verbose --print-certs signed.apk > verify.txt
zipalign -c -P 16 -v 4 signed.apk
sha256sum signed.apk
