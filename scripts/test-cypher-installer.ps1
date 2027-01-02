# Exercise the release installer stub with inert files. No viewer, browser,
# shortcuts, network connection or Codex registration is needed.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$parent = [IO.Path]::GetTempPath().TrimEnd('\')
$root = Join-Path $parent ('CypherInstallerTest-' + [Guid]::NewGuid().ToString('N'))
$setup = Join-Path $root 'Cypher-Setup.exe'
$script = Join-Path $repo 'packaging/windows/install-cypher.ps1'
$target = Join-Path $root 'Test installation'
$connect = Join-Path $target 'Cypher Connect.url'
$utf8 = [Text.UTF8Encoding]::new($false)

function Invoke-SetupTest {
    param([string]$Options, [int]$Expected = 0)
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $setup
    $start.Arguments = '--test-install "' + $target + '" ' + $Options
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $process = [Diagnostics.Process]::Start($start)
    try {
        if (-not $process.WaitForExit(60000)) { throw 'Installer timed out.' }
        if ($process.ExitCode -ne $Expected) {
            $log = if (Test-Path -LiteralPath "$target.log") { Get-Content -LiteralPath "$target.log" -Raw }
            throw "Installer returned $($process.ExitCode) for $Options. $log"
        }
    } finally { $process.Dispose() }
}

function Assert-Components {
    param([bool]$Viewer, [bool]$Mcp, [string]$Origin)
    if ((Test-Path -LiteralPath (Join-Path $target 'cypher-viewer.exe')) -ne $Viewer) { throw 'Unexpected viewer state.' }
    foreach ($name in @('cypher-mcp.exe','tailslide.exe','assets/luau/luau-compile.exe','mcp.json','codex-mcp.toml')) {
        if ((Test-Path -LiteralPath (Join-Path $target $name)) -ne $Mcp) { throw "Unexpected state of $name." }
    }
    if (Test-Path -LiteralPath (Join-Path $target 'luau-compile.exe')) { throw 'Legacy compiler must not be installed at the package root.' }
    if ($Mcp) {
        $config = Get-Content -LiteralPath (Join-Path $target 'mcp.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($config.mcpServers.cypher.command -ne (Join-Path $target 'cypher-mcp.exe')) { throw 'Staged path leaked into client settings.' }
        $line = 'command = "' + (Join-Path $target 'cypher-mcp.exe').Replace('\','\\') + '"'
        if ([IO.File]::ReadAllLines((Join-Path $target 'codex-mcp.toml')) -cnotcontains $line) { throw 'Wrong TOML sidecar path.' }
    }
    if ($Origin) {
        $lines = [IO.File]::ReadAllLines($connect)
        if ($lines.Length -ne 2 -or $lines[0] -cne '[InternetShortcut]' -or $lines[1] -cne "URL=$Origin") {
            throw 'Incorrect dashboard shortcut.'
        }
    } elseif (Test-Path -LiteralPath $connect) { throw 'Unexpected connection.' }
}

New-Item -ItemType Directory -Path $root | Out-Null
try {
    $stage = Join-Path $root 'payload'
    $archive = Join-Path $root 'payload.zip'
    foreach ($name in @('cypher-viewer.exe','cypher-mcp.exe','tailslide.exe','assets/luau/luau-compile.exe','assets/luau/LICENSE.txt','assets/luau/lua_LICENSE.txt','LICENSE','README.md','docs/QUICKSTART.md',
            'docs/MCP.md','docs/TAILSLIDE.md','docs/UPDATES.md','assets/tailslide/LICENSE')) {
        $file = Join-Path $stage $name
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file)) | Out-Null
        [IO.File]::WriteAllText($file, $name, $utf8)
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, $archive)
    $compiler = Join-Path $env:SystemRoot 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    $stub = Join-Path $repo 'packaging/windows/CypherSetup.cs'
    & $compiler /nologo /target:winexe /reference:System.Windows.Forms.dll /reference:System.Drawing.dll ("/out:$setup") ("/resource:$archive,Cypher.payload.zip") ("/resource:$script,Cypher.install.ps1") $stub
    if ($LASTEXITCODE -ne 0) { throw 'Setup compilation failed.' }
    foreach ($invalidOptions in @('--connect-only', '--codex-home', '--remote-origin', '--unknown')) {
        Invoke-SetupTest $invalidOptions 2
        if (Test-Path -LiteralPath $target) { throw 'Invalid arguments changed the installation.' }
    }
    foreach ($invalid in @('http://example.com','https://a@example.com','https://example.com/api','https://example.com/../',
        'https://example.com?x','https://example.com/#x','https://127.1','https://example.com:0','https://example.com:65536',
        'https://bad_host','https://example.com:','https://example.com/%0A')) {
        Invoke-SetupTest "--connect-only --remote-origin $invalid" 2
        $rejected = $false
        try {
            & $script -ConnectOnly -RemoteOrigin $invalid -InstallDir $target -NoShortcuts -NoLaunch -SkipCodexRegistration
        } catch {
            if ($_.Exception.Message -notmatch '^Enter an HTTPS host') { throw }
            $rejected = $true
        }
        if (-not $rejected -or (Test-Path -LiteralPath $target)) { throw "Accepted $invalid" }
    }
    Invoke-SetupTest '--connect-only --remote-origin https://Cypher.home.arpa:8443'
    Assert-Components $false $false 'https://cypher.home.arpa:8443/'
    Invoke-SetupTest '--without-mcp'
    Assert-Components $true $false 'https://cypher.home.arpa:8443/'
    Invoke-SetupTest ''
    Assert-Components $true $true 'https://cypher.home.arpa:8443/'
    $viewer = Join-Path $target 'cypher-viewer.exe'
    [IO.File]::WriteAllText($viewer, 'old viewer', $utf8)
    Invoke-SetupTest '--connect-only --remote-origin https://[::1]:443/'
    Assert-Components $true $true 'https://[::1]/'
    if ([IO.File]::ReadAllText($viewer) -ne 'old viewer') { throw 'Connect replaced the existing viewer.' }
    # Packaging failures must never retire a working viewer or leave a partial installation.
    $incomplete = Join-Path $root 'incomplete.zip'
    $fixture = Join-Path $root 'incomplete'
    [IO.Directory]::CreateDirectory($fixture) | Out-Null
    [IO.File]::WriteAllText((Join-Path $fixture 'cypher-viewer.exe'), 'replacement', $utf8)
    [IO.Compression.ZipFile]::CreateFromDirectory($fixture, $incomplete)
    $rejected = $false
    try {
        & $script -Payload $incomplete -InstallDir $target -NoShortcuts -NoLaunch -SkipCodexRegistration
    } catch {
        if ($_.Exception.Message -notmatch '^Missing payload file') { throw }
        $rejected = $true
    }
    if (-not $rejected -or [IO.File]::ReadAllText($viewer) -ne 'old viewer') { throw 'Broken package displaced the viewer.' }
    if (Get-ChildItem -LiteralPath $root -Directory -Filter '.cypher-stage-*') { throw 'Broken package left staged files.' }
    Assert-Components $true $true 'https://[::1]/'
    Invoke-SetupTest '--without-mcp --remote-origin https://192.168.1.50:8453/'
    Assert-Components $true $false 'https://192.168.1.50:8453/'
    $backups = @(Get-ChildItem -LiteralPath $root -Directory -Filter '.cypher-backup-*')
    if ($backups.Count -ne 3) { throw 'An upgrade backup was lost.' }
    $target = Join-Path $root 'Fresh viewer'
    $connect = Join-Path $target 'Cypher Connect.url'
    Invoke-SetupTest '--without-mcp'
    Assert-Components $true $false ''
    Invoke-SetupTest '--remote-origin https://cypher.home.arpa/'
    Assert-Components $true $true 'https://cypher.home.arpa/'
    $target = Join-Path $root 'Unrelated'
    New-Item -ItemType Directory -Path $target | Out-Null
    $unrelated = Join-Path $target 'keep.txt'
    [IO.File]::WriteAllText($unrelated, 'keep', $utf8)
    Invoke-SetupTest '--connect-only --remote-origin https://cypher.home.arpa/' 1
    if ([IO.File]::ReadAllText($unrelated) -ne 'keep' -or (Test-Path -LiteralPath (Join-Path $target 'Cypher Connect.url'))) {
        throw 'Connect changed an unrelated folder.'
    }
    Write-Host 'Component installs, upgrades, invalid arguments, incomplete packages, backups and HTTPS validation passed.'
} finally {
    if (Test-Path -LiteralPath $root) {
        $resolved = (Resolve-Path -LiteralPath $root).Path
        if ($resolved -eq $root -and (Split-Path -Parent $resolved) -eq $parent -and (Split-Path -Leaf $resolved) -like 'CypherInstallerTest-*') {
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
