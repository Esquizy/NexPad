[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+(-test\.\d+)?$')] [string] $Version,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string] $Commit,
    [Parameter(Mandatory)] [ValidateSet('test', 'preview', 'stable')] [string] $Channel,
    [string] $Iscc,
    [switch] $PortableOnly,
    [ValidateSet('test', 'preview')] [string] $TesterPreset,
    [string] $WhatToTest,
    [string] $KnownIssues
)

function Write-WizardImage([string] $OutputPath) {
    Add-Type -AssemblyName System.Drawing.Common
    $portrait = [Drawing.Image]::FromFile((Join-Path $PSScriptRoot '..\docs\team\nika.jpg'))
    $bitmap = [Drawing.Bitmap]::new(164, 314)
    $canvas = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $canvas.Clear([Drawing.Color]::FromArgb(20, 31, 35))
        $canvas.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $height = [int](148 * $portrait.Height / $portrait.Width)
        $canvas.DrawImage($portrait, 8, [int]((314 - $height) / 2), 148, $height)
        $accent = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(164, 222, 214))
        try { $canvas.FillRectangle($accent, 8, 262, 148, 4) } finally { $accent.Dispose() }
        $bitmap.Save($OutputPath, [Drawing.Imaging.ImageFormat]::Bmp)
    } finally {
        $canvas.Dispose()
        $bitmap.Dispose()
        $portrait.Dispose()
    }
}

$ErrorActionPreference = 'Stop'
$channels = @{
    test = @{ Branch = 'test'; Identity = 'NexPad.Experimental'; Label = 'Экспериментальная' }
    preview = @{ Branch = 'dev'; Identity = 'NexPad.Preview'; Label = 'Предрелизная' }
    stable = @{ Branch = 'main'; Identity = 'NexPad'; Label = 'Стабильная' }
}
$identity = $channels[$Channel]
if ($TesterPreset -and (-not $PortableOnly -or -not $WhatToTest.Trim() -or -not $KnownIssues.Trim())) {
    throw 'Для пакета тестировщика укажите -PortableOnly, -WhatToTest и -KnownIssues.'
}
$payload = Get-Item -LiteralPath $Exe
if ($payload.PSIsContainer -or $payload.Extension -ine '.exe') {
    throw 'Укажите файл EXE проверенной сборки NexPad.'
}
if (Test-Path -LiteralPath $OutputDirectory) {
    throw 'Укажите новый каталог вывода, чтобы не перезаписать готовые пакеты.'
}
if (-not $PortableOnly) {
    if (-not $Iscc) { $Iscc = (Get-Command ISCC.exe -CommandType Application).Source }
    $Iscc = (Get-Item -LiteralPath $Iscc).FullName
}

$destination = New-Item -ItemType Directory -Path $OutputDirectory
$updater = Join-Path $destination.FullName 'NexPad.exe'
Copy-Item -LiteralPath $payload.FullName -Destination $updater
$zipName = 'NexPad-Portable.zip'
$portableName = 'NexPad_Portable_Launcher.exe'
$portable = Join-Path $destination.FullName $portableName
Copy-Item -LiteralPath $updater -Destination $portable
$zipInputs = @($portable)
if ($TesterPreset) {
    $presetChannel = $TesterPreset.ToLowerInvariant()
    $presetLabel = $channels[$presetChannel].Label
    $zipName = "NexPad-$Version-$presetChannel-Tester-Portable.zip"
    $presetFile = Join-Path $destination.FullName 'NexPad.channel'
    $offer = if ($presetChannel -eq 'preview') { 'dev' } else { 'test' }
    Set-Content -LiteralPath $presetFile -Value $offer -Encoding ascii
    $readme = Join-Path $destination.FullName 'README-RU.txt'
    @"
NexPad $Version — предложение канала: $presetLabel

Распакуйте в отдельную пустую папку. Запустите NexPad_Portable_Launcher.exe.
На первом запуске прочитайте «Что нового?» и предупреждение.
Канал меняется только после явного подтверждения.

Что проверить
$WhatToTest

Известные ограничения
$KnownIssues

Обратная связь: https://forms.yandex.ru/u/6b32b7f0aeb3522a810cd0a9
"@ | Set-Content -LiteralPath $readme -Encoding utf8
    $zipInputs += @($presetFile, $readme)
}
Compress-Archive -LiteralPath $zipInputs -DestinationPath (Join-Path $destination.FullName $zipName)

$assetNames = @('NexPad.exe', $portableName, $zipName)
if (-not $PortableOnly) {
    $wizardImage = Join-Path $destination.FullName 'wizard-portrait.bmp'
    try {
        Write-WizardImage $wizardImage
        & $Iscc "/DIdentity=$($identity.Identity)" "/DChannelLabel=$($identity.Label)" "/DVersion=$Version" "/DPayload=$($destination.FullName)" "/DWizardPortrait=$wizardImage" "/O$($destination.FullName)" (Join-Path $PSScriptRoot 'NexPad.iss')
        if ($LASTEXITCODE -ne 0) { throw "ISCC завершился с кодом $LASTEXITCODE." }
    } finally {
        if (Test-Path -LiteralPath $wizardImage) { Remove-Item -LiteralPath $wizardImage }
    }
    $assetNames += 'NexPad_Setup.exe'
}

$assets = foreach ($name in $assetNames) {
    $file = Get-Item -LiteralPath (Join-Path $destination.FullName $name)
    [ordered]@{
        name = $name
        bytes = $file.Length
        sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
}
$manifest = [ordered]@{
    schema = 1
    channel = $Channel.ToLowerInvariant()
    branch = $identity.Branch
    identity = $identity.Identity
    version = $Version
    commit = $Commit.ToLowerInvariant()
    assets = @($assets)
}
$manifestName = "manifest-$Channel.json"
if ($TesterPreset) {
    $manifest.suggested_channel = $presetChannel
    $manifestName = "manifest-tester-$presetChannel.json"
}
$manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $destination.FullName $manifestName) -Encoding utf8
