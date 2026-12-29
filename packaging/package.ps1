[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $OutputDirectory,
    [Parameter(Mandatory)] [ValidatePattern('^\d+\.\d+\.\d+(?:-(?:dev|test)\.\d+)?$')] [string] $Version,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string] $Commit,
    [Parameter(Mandatory)] [ValidateSet('test', 'preview', 'stable')] [string] $Channel,
    [string] $Iscc,
    [switch] $PortableOnly,
    [ValidateSet('test', 'preview')] [string] $TesterPreset,
    [string] $WhatToTest,
    [string] $KnownIssues
)

function Write-WizardPortraits([string] $PortraitDirectory, [string] $OutputDirectory) {
    Add-Type -AssemblyName System.Drawing.Common
    $pages = @(
        @{ Key = 'welcome'; Source = 'team-lead-nika.png'; Name = 'Ника'; Role = 'Руководитель' }
        @{ Key = 'info'; Source = 'designer-lina.png' }
        @{ Key = 'directory'; Source = 'developer-ray.png' }
        @{ Key = 'tasks'; Source = 'docs-coordinator-nora.png' }
        @{ Key = 'ready'; Source = 'release-manager-vega.png' }
        @{ Key = 'finished'; Source = 'qa-tester-yuna.png'; Name = 'Юна'; Role = 'Тестировщик' }
    )
    $accent = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(164, 222, 214))
    $nameFont = [Drawing.Font]::new('Segoe UI', 22, [Drawing.FontStyle]::Bold, [Drawing.GraphicsUnit]::Pixel)
    $roleFont = [Drawing.Font]::new('Segoe UI', 17, [Drawing.FontStyle]::Bold, [Drawing.GraphicsUnit]::Pixel)
    try {
        foreach ($page in $pages) {
            $portrait = [Drawing.Image]::FromFile((Join-Path $PortraitDirectory $page.Source))
            $height = if ($page.Name) { 314 } else { 164 }
            $photoHeight = if ($page.Name) { 244 } else { 164 }
            $bitmap = [Drawing.Bitmap]::new(164, $height)
            $canvas = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $canvas.Clear([Drawing.Color]::FromArgb(20, 31, 35))
                $canvas.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $scale = [Math]::Max(164.0 / $portrait.Width, $photoHeight / [double]$portrait.Height)
                $width = [int](164 / $scale)
                $cropHeight = [int]($photoHeight / $scale)
                $source = [Drawing.Rectangle]::new(([int](($portrait.Width - $width) / 2)), ([int](($portrait.Height - $cropHeight) / 2)), $width, $cropHeight)
                $target = [Drawing.Rectangle]::new(0, 0, 164, $photoHeight)
                $canvas.DrawImage($portrait, $target, $source, [Drawing.GraphicsUnit]::Pixel)
                if ($page.Name) {
                    $canvas.DrawString($page.Name, $nameFont, $accent, 8, 250)
                    $canvas.DrawString($page.Role, $roleFont, $accent, 8, 278)
                }
                $bitmap.Save((Join-Path $OutputDirectory "$($page.Key).bmp"), [Drawing.Imaging.ImageFormat]::Bmp)
            } finally {
                $canvas.Dispose()
                $bitmap.Dispose()
                $portrait.Dispose()
            }
        }
    } finally {
        $roleFont.Dispose()
        $nameFont.Dispose()
        $accent.Dispose()
    }
}

$ErrorActionPreference = 'Stop'
$channels = @{
    test = @{ Branch = 'test'; Identity = 'NexPad.Experimental'; Label = 'Экспериментальная' }
    preview = @{ Branch = 'dev'; Identity = 'NexPad.Preview'; Label = 'Предрелизная' }
    stable = @{ Branch = 'main'; Identity = 'NexPad'; Label = 'Стабильная' }
}
$identity = $channels[$Channel]
$versionPattern = switch ($Channel) {
    test { '^\d+\.\d+\.\d+-test\.(?:0|[1-9][0-9]*)$' }
    preview { '^\d+\.\d+\.\d+-dev\.\d+$' }
    stable { '^\d+\.\d+\.\d+$' }
}
if ($Version -notmatch $versionPattern) { throw "Version $Version does not match package channel $Channel." }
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
    $wizardAssets = (New-Item -ItemType Directory -Path (Join-Path $destination.FullName 'wizard-assets')).FullName
    try {
        Write-WizardPortraits (Join-Path $PSScriptRoot 'portraits') $wizardAssets
        & $Iscc "/DIdentity=$($identity.Identity)" "/DChannelLabel=$($identity.Label)" "/DVersion=$Version" "/DPayload=$($destination.FullName)" "/DWizardAssets=$wizardAssets" "/O$($destination.FullName)" (Join-Path $PSScriptRoot 'NexPad.iss')
        if ($LASTEXITCODE -ne 0) { throw "ISCC завершился с кодом $LASTEXITCODE." }
    } finally {
        foreach ($name in @('welcome','info','directory','tasks','ready','finished')) {
            $file = Join-Path $wizardAssets "$name.bmp"
            if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
        }
        Remove-Item -LiteralPath $wizardAssets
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
