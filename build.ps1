# Сборка VASU+.exe: Rust-программа + папка lib, дописанная в конец exe zip-архивом.
# При первом запуске exe спрашивает папку установки и распаковывает lib туда.
param([string]$out = (Join-Path $PSScriptRoot "VASU+.exe"))
$ErrorActionPreference = "Continue"  # cargo пишет ход сборки в stderr
Set-Location $PSScriptRoot
cargo build --release 2>&1 | Out-Host
if ($LASTEXITCODE -ne 0) { throw "cargo build завершился с ошибкой" }

$ErrorActionPreference = "Stop"  # дальше любая ошибка (например, exe занят) прерывает сборку
$zip = Join-Path $env:TEMP "vasu_lib.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Add-Type -AssemblyName System.IO.Compression.FileSystem
# includeBaseDirectory: записи вида lib/..., программа отрезает первую папку
[IO.Compression.ZipFile]::CreateFromDirectory((Resolve-Path lib), $zip, [IO.Compression.CompressionLevel]::Optimal, $true)

$o = [IO.File]::Create($out)
foreach ($f in "target\release\vasu.exe", $zip) {
    $i = [IO.File]::OpenRead((Resolve-Path $f))
    $i.CopyTo($o)
    $i.Close()
}
$o.Close()
Remove-Item $zip
"Готово: $out ($([math]::Round((Get-Item $out).Length / 1MB)) МБ)"
