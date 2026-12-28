[CmdletBinding()]
param([string]$GraphifyExe = $env:NEXPAD_GRAPHIFY_EXE)
$ErrorActionPreference = 'Stop'
if (-not $GraphifyExe) {
    $localLauncher = Join-Path (Split-Path -Parent $PSScriptRoot) '.nexpad-tools\graphify.cmd'
    if (Test-Path -LiteralPath $localLauncher) { $GraphifyExe = $localLauncher }
}
if (-not $GraphifyExe) {
    $cmd = Get-Command graphify -ErrorAction SilentlyContinue
    if (-not $cmd) { throw 'Graphify not found. Install graphifyy==0.9.137 or pass -GraphifyExe.' }
    $GraphifyExe = $cmd.Source
}
$version = & $GraphifyExe --version
if ($LASTEXITCODE -ne 0 -or $version -notmatch '0\.9\.137') { throw "Expected Graphify 0.9.137; got $version" }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$target = Join-Path $repo 'docs/architecture/graphify'
$tempRoot = [System.IO.Path]::GetTempPath()
$stage = Join-Path $tempRoot ('nexpad-graphify-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    Push-Location $repo
    try {
        # Index a detached local clone at HEAD, never working-tree/private files.
        $sha = git -C $repo rev-parse HEAD
        if ($LASTEXITCODE -ne 0) { throw 'Cannot resolve source commit.' }
        $source = Join-Path $stage 'source'
        git clone --quiet --local --no-hardlinks --no-checkout $repo $source
        if ($LASTEXITCODE -ne 0) { throw 'Cannot create isolated local source snapshot.' }
        git -C $source checkout --quiet --detach $sha
        if ($LASTEXITCODE -ne 0) { throw 'Cannot check out source snapshot.' }
        Copy-Item -LiteralPath (Join-Path $repo '.graphifyignore') -Destination (Join-Path $source '.graphifyignore') -Force
        & $GraphifyExe extract $source --code-only --max-workers 4 --out $stage
        if ($LASTEXITCODE -ne 0) { throw 'Graphify code-only extraction failed.' }
        & $GraphifyExe cluster-only $stage --no-label
        if ($LASTEXITCODE -ne 0) { throw 'Graphify local clustering failed.' }
        $generated = Join-Path $stage 'graphify-out'
        $map = Get-Content -LiteralPath (Join-Path $generated 'graph.json') -Raw | ConvertFrom-Json
        $tracked = @(git -C $source ls-files)
        if ($LASTEXITCODE -ne 0) { throw 'Cannot verify tracked source paths.' }
        foreach ($node in $map.nodes) {
            if ($node.source_file -and $tracked -notcontains ($node.source_file.Replace('\','/'))) {
                throw "Graph includes an untracked or unexpected file: $($node.source_file)"
            }
        }
        New-Item -ItemType Directory -Force -Path $target | Out-Null
        $report = Join-Path $generated 'GRAPH_REPORT.md'
        $reportText = [System.IO.File]::ReadAllText($report)
        $reportText = $reportText -replace '(?m)^# Graph Report - [^\r\n]+', '# Graph Report - NexPad'
        $reportText = $reportText.Replace('Run `graphify update .` after code changes (no API cost).','Run `scripts/update-graph.ps1` after committed source changes (no API cost).')
        [System.IO.File]::WriteAllText($report,$reportText,[System.Text.UTF8Encoding]::new($false))
        foreach ($name in @('graph.json','graph.html','GRAPH_REPORT.md')) {
            Copy-Item -LiteralPath (Join-Path $generated $name) -Destination (Join-Path $target $name) -Force
        }
        Write-Host "Updated $($map.nodes.Count) nodes, $($map.links.Count) edges in $target"
    } finally { Pop-Location }
} finally {
    $resolved = (Resolve-Path -LiteralPath $stage).Path
    $expectedRoot = (Resolve-Path -LiteralPath $tempRoot).Path.TrimEnd('\','/') + [System.IO.Path]::DirectorySeparatorChar
    if ($resolved.StartsWith($expectedRoot,[System.StringComparison]::OrdinalIgnoreCase) -and (Split-Path $resolved -Leaf) -match '^nexpad-graphify-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
