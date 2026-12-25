#!/usr/bin/env bash
# indir.sh APK EXE : dosyaları indir/ klasörüne koyar ve indir/surum.json dosyasını yazar.
# İndirme sitesi ve oyundaki "Güncelle" düğmesi sürümü bu dosyadan okur.
set -euo pipefail
apk=$(realpath "$1") exe=$(realpath "$2")
cd "$(dirname "$0")/../indir"
[ "$apk" -ef CebimdekiBiyoloji.apk ] || cp "$apk" CebimdekiBiyoloji.apk
[ "$exe" -ef CebimdekiBiyoloji.exe ] || cp "$exe" CebimdekiBiyoloji.exe
surum=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
printf '{"surum":"%s","tarih":"%s","apk":%s,"exe":%s}\n' "$surum" "$(date -u +%F)" "$(stat -c %s CebimdekiBiyoloji.apk)" "$(stat -c %s CebimdekiBiyoloji.exe)" > surum.json
sed -i "s/^## İndir (.*)/## İndir ($surum)/" ../README.md
