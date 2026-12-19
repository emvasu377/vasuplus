# Копия паков CompLock в релизе "packs": приложение берёт их оттуда, потому что сайт без VPN открывается не у всех.
# Запускать после каждого обновления lib\pack-data.json: докачивает и выкладывает только новые файлы.
$ErrorActionPreference = 'Stop'
$repo = 'emvasu377/vasuplus'
$pack = Get-Content "$PSScriptRoot\..\lib\pack-data.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$urls = $pack.files.PSObject.Properties | ForEach-Object { $_.Value.parts.url } | Sort-Object -Unique
$have = @((gh release view packs --repo $repo --json assets | ConvertFrom-Json).assets.name)
$dir = New-Item -ItemType Directory (Join-Path $env:TEMP "vasu-packs-$([guid]::NewGuid())")
foreach ($u in $urls) {
    $name = Split-Path $u -Leaf
    if ($have -contains $name) { continue }
    curl.exe -sS -f -L -A 'Mozilla/5.0' -o "$dir\$name" "https://deadlockconfig.com$u"
    if ($LASTEXITCODE) { throw "не скачался $name" }
    gh release upload packs "$dir\$name" --repo $repo
    if ($LASTEXITCODE) { throw "не загрузился $name" }
    "выложен $name"
}
Remove-Item $dir -Recurse -Force
