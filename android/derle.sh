#!/usr/bin/env bash
# Rust kodunu dört işlemci türü için derler ve APK'yı üretir.
# Gerekenler: ANDROID_HOME (platform 36), ANDROID_NDK_HOME (r28 ya da yenisi), JDK 17+, rustup.
set -euo pipefail
cd "$(dirname "$0")"

NDK=${ANDROID_NDK_HOME:?ANDROID_NDK_HOME tanımlı değil}
ARACLAR=$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin)
API=21

rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android

derle() { # rust hedefi, NDK adı, APK klasörü
    local degisken=CARGO_TARGET_$(echo "$1" | tr 'a-z-' 'A-Z_')
    # Şifreleme kütüphanesinin (ring) C kodu NDK ile derlenir
    local alt=${1//-/_}
    # 16384: Android 15+ telefonların bir kısmı 16 KB bellek sayfası kullanır
    env "CC_$alt=$ARACLAR/$2$API-clang" "AR_$alt=$ARACLAR/llvm-ar" "${degisken}_LINKER=$ARACLAR/$2$API-clang" \
        "${degisken}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384 -Clink-arg=-Wl,-z,defs" \
        cargo rustc --quiet --manifest-path ../Cargo.toml --lib --release --crate-type cdylib \
        --target "$1" --target-dir "../target/android-$3"
    mkdir -p "app/src/main/jniLibs/$3"
    cp "../target/android-$3/$1/release/libcebimdeki.so" "app/src/main/jniLibs/$3/"
    echo "$3 hazır"
}
# Ayrı klasörlere derlendikleri için birbirlerini beklemezler
isler=()
derle aarch64-linux-android aarch64-linux-android arm64-v8a & isler+=($!)
derle armv7-linux-androideabi armv7a-linux-androideabi armeabi-v7a & isler+=($!)
derle x86_64-linux-android x86_64-linux-android x86_64 & isler+=($!)
derle i686-linux-android i686-linux-android x86 & isler+=($!)
for i in "${isler[@]}"; do wait "$i"; done

./gradlew --no-daemon assembleRelease
ls -l app/build/outputs/apk/release/*.apk
