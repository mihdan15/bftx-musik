# Membangun BFTX Musik untuk Android dengan alat di ..\..\.tools (JDK 17,
# Android SDK dan NDK, Gradle, Rust dengan cargo-ndk).
#   .\bangun.ps1                                  APK rilis (arm64, arm 32 bit, x86_64)
#   .\bangun.ps1 ":app:assembleDebug"             APK debug
#   .\bangun.ps1 ":app:testDebugUnitTest"         uji Kotlin
#   .\bangun.ps1 ":app:assembleDebug -Pabi=x86_64" hanya satu jenis prosesor
param([string]$Tugas = ":app:assembleRelease")

$alat = Join-Path (Split-Path (Split-Path $PSScriptRoot -Parent) -Parent) ".tools"
$env:JAVA_HOME = Join-Path $alat "jdk-17"
$env:ANDROID_HOME = Join-Path $alat "android-sdk"
$env:ANDROID_SDK_ROOT = $env:ANDROID_HOME
$env:GRADLE_USER_HOME = Join-Path $alat "gradle-home"
$env:RUSTUP_HOME = Join-Path $alat "rust\rustup"
$env:CARGO_HOME = Join-Path $alat "rust\cargo"
$env:Path = "$env:JAVA_HOME\bin;$env:CARGO_HOME\bin;$env:Path"

& (Join-Path $alat "gradle-8.14.3\bin\gradle.bat") -p $PSScriptRoot --console=plain @($Tugas -split "\s+")
exit $LASTEXITCODE
