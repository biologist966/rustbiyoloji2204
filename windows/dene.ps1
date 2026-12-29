# paketle.ps1'in ürettiği paketi geçici bir sertifikayla imzalayıp kurar, açar, ekran görüntüsünü alır.
# Yalnızca GitHub'ın geçici bilgisayarları içindir: sertifikayı güvenilenlere ekler.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Bu betik yalnızca GitHub Actions içindir.' }
Set-Location "$PSScriptRoot\.."
$yer = 'target\magaza\deneme'
New-Item -ItemType Directory -Force $yer | Out-Null
$m = [xml](Get-Content -Raw target\magaza\paket\AppxManifest.xml)
$sdk = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1).DirectoryName

function Ekran($ad) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $r = [Drawing.Bitmap]::new($b.Width, $b.Height)
    [Drawing.Graphics]::FromImage($r).CopyFromScreen(0, 0, 0, 0, $b.Size)
    $r.Save("$PWD\$yer\$ad.png")
    # Küçük bir kopyası çalışmanın kaydına da yazılır: base64 -d ile resme dönüşür
    $k = [Drawing.Bitmap]::new($r, 640, [int](640 * $b.Height / $b.Width))
    $a = [IO.MemoryStream]::new()
    $k.Save($a, [Drawing.Imaging.ImageFormat]::Jpeg)
    "EKRAN $ad $([Convert]::ToBase64String($a.ToArray()))" | Out-Host
}
$sert = New-SelfSignedCertificate -Type Custom -Subject $m.Package.Identity.Publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
Export-Certificate -Cert $sert -FilePath $env:TEMP\d.cer | Out-Null
Import-Certificate $env:TEMP\d.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null

function Dene($msix, $ad) {
    & $sdk\signtool.exe sign /fd SHA256 /sha1 $sert.Thumbprint $msix | Out-Host
    if ($LASTEXITCODE) { throw 'İmzalanamadı' }
    Add-AppxPackage $msix
    $p = Get-AppxPackage $m.Package.Identity.Name
    Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!CebimdekiBiyoloji"
    Start-Sleep 20
    Ekran $ad
    $s = Get-Process CebimdekiBiyoloji -ErrorAction Ignore
    "$ad : çalışıyor=$([bool]$s) pencere='$($s.MainWindowTitle)'" | Tee-Object -Append $yer\sonuc.txt | Out-Host
    $kayit = Get-ChildItem -Recurse "$env:LOCALAPPDATA\Packages\$($p.PackageFamilyName)" -Filter kayit.json -ErrorAction Ignore
    "$ad : kayıt=$($kayit.FullName)" | Tee-Object -Append $yer\sonuc.txt | Out-Host
    if ($s) { $s | Stop-Process -Force }
    else {
        Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error', 'Windows Error Reporting' } -MaxEvents 3 -ErrorAction Ignore | Format-List TimeCreated, Message | Out-Host
    }
    Remove-AppxPackage $p.PackageFullName
    return [bool]$s
}

# 1) Mağazaya gidecek paketin kendisi. Bu bilgisayarda ekran kartı yoktur: oyun açılamadığını yazıyla söylemelidir.
$asil = Copy-Item target\magaza\CebimdekiBiyoloji_*.msix $yer\asil.msix -PassThru
$null = Dene $asil.FullName 'ekran-karti-yok'

# 2) Aynı paket, ekran kartının yerini tutan Mesa ile: oyun gerçekten açılmalıdır.
$surum = '26.3.3'
Invoke-WebRequest "https://github.com/pal1000/mesa-dist-win/releases/download/$surum/mesa3d-$surum-release-msvc.7z" -OutFile $env:TEMP\mesa.7z
7z x $env:TEMP\mesa.7z "-o$env:TEMP\mesa" -y | Out-Null
Copy-Item -Recurse target\magaza\paket $env:TEMP\paket2
Copy-Item $env:TEMP\mesa\x64\*.dll $env:TEMP\paket2
# Ekran kartı gerektirmeyen çizici; kurulan uygulama da görsün diye bilgisayarın ayarına yazılır
[Environment]::SetEnvironmentVariable('GALLIUM_DRIVER', 'llvmpipe', 'Machine')
[Environment]::SetEnvironmentVariable('GALLIUM_DRIVER', 'llvmpipe', 'User')
$env:GALLIUM_DRIVER = 'llvmpipe'
# Önce kurmadan: açılmazsa nedeni çıkış kodundan ve hata yazısından anlaşılır
$d = Start-Process $env:TEMP\paket2\CebimdekiBiyoloji.exe -PassThru -RedirectStandardError $env:TEMP\hata.txt
Start-Sleep 15
Ekran 'kurmadan'
if ($d.HasExited) { "kurmadan: çıkış kodu $('{0:x}' -f $d.ExitCode)"; Get-Content $env:TEMP\hata.txt } else { 'kurmadan: çalışıyor'; $d | Stop-Process -Force }
& $sdk\makeappx.exe pack /d $env:TEMP\paket2 /p "$yer\mesa.msix" /o | Out-Null
$acildi = Dene (Resolve-Path "$yer\mesa.msix").Path 'acilis'
Remove-Item $yer\*.msix
if (-not $acildi) { throw 'Oyun açılmadı' }
