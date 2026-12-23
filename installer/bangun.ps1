# Membangun pemasang Windows BFTX Musik dengan Inno Setup 7. Programnya dicari
# di ..\..\.tools\inno-setup, lalu di PATH.
#   .\bangun.ps1                   dari target\release\bftx-musik.exe
#   .\bangun.ps1 -Exe D:\lain.exe  dari exe lain
#   .\bangun.ps1 -Uji              pemasang "BFTX Musik Uji", terpisah dari yang sungguhan
# Hasilnya di target\installer.
param([string]$Exe, [switch]$Uji)

$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo "target\release\bftx-musik.exe" }
if (-not (Test-Path $Exe)) {
    Write-Error "$Exe belum ada. Bangun dulu dengan: cargo build --release -p bftx-musik-app"
    exit 1
}

$alat = Join-Path (Split-Path $repo -Parent) ".tools\inno-setup\*\ISCC.exe"
$iscc = @(Get-Item $alat -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Name } -Descending | ForEach-Object FullName)
$iscc += @(Get-Command ISCC.exe -ErrorAction SilentlyContinue | ForEach-Object Source)
if (-not $iscc) {
    Write-Error "Inno Setup tidak ditemukan. Pasang dari https://jrsoftware.org/isinfo.php"
    exit 1
}

$pilihan = @("/DExe=$((Resolve-Path $Exe).Path)", "--quiet-progress")
if ($Uji) { $pilihan += "/DTest", "--output-filename=bftx-musik-uji-installer" }
& $iscc[0] @pilihan (Join-Path $PSScriptRoot "bftx-musik.iss")
exit $LASTEXITCODE
