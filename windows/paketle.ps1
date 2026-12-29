# Microsoft Store için MSIX paketi üretir ("Güncelle" düğmesi ve Gemini olmadan).
# Paket imzasızdır: mağaza onaylayınca kendisi imzalar. Çift tıklayarak kurulamaz, yalnızca mağazaya yüklenir.
#
# Gerekenler: Windows, rustup, Visual Studio C++ araçları, Windows SDK. Bilgisayarda yoksa GitHub'da
# Actions > "Mağaza paketi" çalıştırılabilir. Değerler Partner Center > Product identity sayfasından harfi harfine alınır.
param(
    [Parameter(Mandatory)][string]$Ad,          # Package/Identity/Name
    [Parameter(Mandatory)][string]$Yayinci,     # Package/Identity/Publisher (CN=...)
    [Parameter(Mandatory)][string]$YayinciAdi   # Package/Properties/PublisherDisplayName
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\.."

# Mağazada sürümün ilk sayısı 0 olamaz, son sayısı 0 olmalıdır: 0.4.1 -> 1.4.1.0, 1.2.3 -> 2.2.3.0
$v = [version](Select-String Cargo.toml -Pattern '^version = "([\d.]+)"' | Select-Object -First 1).Matches.Groups[1].Value
$surum = "$($v.Major + 1).$($v.Minor).$($v.Build).0"

# crt-static: oyun ayrıca Visual C++ dosyaları istemesin
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --features magaza --target x86_64-pc-windows-msvc

$cikti = 'target\magaza'
$paket = "$cikti\paket"
Remove-Item -Recurse -Force $cikti -ErrorAction Ignore
New-Item -ItemType Directory $paket | Out-Null
Copy-Item target\x86_64-pc-windows-msvc\release\cebimdeki-biyoloji.exe $paket\CebimdekiBiyoloji.exe
Copy-Item -Recurse windows\simge $paket\simge

$m = Get-Content -Raw -Encoding utf8 windows\AppxManifest.xml
$alanlar = @{ '@AD@' = $Ad; '@YAYINCI@' = $Yayinci; '@YAYINCI_ADI@' = $YayinciAdi; '@SURUM@' = $surum }
foreach ($k in $alanlar.Keys) { $m = $m.Replace($k, [Security.SecurityElement]::Escape($alanlar[$k])) }
[IO.File]::WriteAllText("$PWD\$paket\AppxManifest.xml", $m)

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
$sdk = $sdk.DirectoryName
# resources.pri: Windows ekrana göre doğru boydaki simgeyi bununla bulur
& $sdk\makepri.exe createconfig /cf $cikti\pri.xml /dq tr-TR /o
# Dil ve ölçek için ayrı paket dosyaları üretilmesin
$c = [xml](Get-Content -Raw $cikti\pri.xml)
$c.resources.packaging | ForEach-Object { if ($_) { [void]$c.resources.RemoveChild($_) } }
$c.Save("$PWD\$cikti\pri.xml")
& $sdk\makepri.exe new /pr $paket /cf $cikti\pri.xml /mn $paket\AppxManifest.xml /of $cikti\resources.pri /o
Move-Item $cikti\resources.pri $paket
& $sdk\makeappx.exe pack /d $paket /p "$cikti\CebimdekiBiyoloji_${surum}_x64.msix" /o
Get-Item $cikti\*.msix
