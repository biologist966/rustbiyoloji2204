#!/usr/bin/env bash
# indir.sh APK EXE : dosyaları indir/ klasörüne koyar ve indir/surum.json dosyasını yazar.
# İndirme sitesi ve oyundaki "Güncelle" düğmesi sürümü bu dosyadan okur.
set -euo pipefail
apk=$(realpath "$1") exe=$(realpath "$2")
cd "$(dirname "$0")/../indir"
[ "$apk" -ef CebimdekiBiyoloji.apk ] || cp "$apk" CebimdekiBiyoloji.apk
[ "$exe" -ef CebimdekiBiyoloji.exe ] || cp "$exe" CebimdekiBiyoloji.exe
surum=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
satir() { printf '"%s": { "ad": "CebimdekiBiyoloji.%s", "boyut": %s, "sha256": "%s" }' "$1" "$1" "$(stat -c %s "CebimdekiBiyoloji.$1")" "$(sha256sum "CebimdekiBiyoloji.$1" | cut -d' ' -f1)"; }
printf '{\n  "surum": "%s",\n  "tarih": "%s",\n  %s,\n  %s\n}\n' "$surum" "$(date -u +%F)" "$(satir apk)" "$(satir exe)" > surum.json
sed -i "s/^## İndir (.*)/## İndir ($surum)/" ../README.md
