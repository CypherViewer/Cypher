[CmdletBinding()]
param(
    [string]$Payload = (Join-Path $PSScriptRoot 'Cypher-payload.zip'),
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Cypher'),
    [switch]$NoShortcuts,
    [switch]$NoLaunch,
    [switch]$SkipCodexRegistration,
    [string]$CodexHome
)
$ErrorActionPreference = 'Stop'

function Register-CodexMcp {
    param([string]$Sidecar, [string]$IsolatedHome)
    # Use Codex's own configuration writer; it preserves unrelated servers.
    $codex = Get-Command codex.exe, codex.cmd -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $cli = if ($codex) { $codex.Source } else { $null }
    if (-not $cli -and (Get-Command Get-AppxPackage -ErrorAction SilentlyContinue)) {
        $app = Get-AppxPackage -Name OpenAI.Codex -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($app) {
            $candidate = Join-Path $app.InstallLocation 'app/resources/codex.exe'
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { $cli = $candidate }
        }
    }
    if (-not $cli) { throw 'Codex CLI was not found.' }
    $previousHome = $env:CODEX_HOME
    try {
        if ($IsolatedHome) {
            $isolated = [IO.Path]::GetFullPath($IsolatedHome)
            $default = Join-Path ([Environment]::GetFolderPath('UserProfile')) '.codex'
            if ([string]::Equals($isolated.TrimEnd('\'), $default, [StringComparison]::OrdinalIgnoreCase)) {
                throw 'Test Codex home must differ from the normal Codex home.'
            }
            New-Item -ItemType Directory -Force -Path $isolated | Out-Null
            $env:CODEX_HOME = $isolated
        }
        # PowerShell 5.1 can otherwise stop on Codex's harmless stderr warnings.
        $ErrorActionPreference = 'Continue'
        $output = @(& $cli mcp get cypher --json 2>&1)
        $status = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($status -eq 0) {
            # An existing entry may specify its own tools, environment or settings.
            # Keep those intact, and never replace a differently configured server.
            $json = ($output | Where-Object { $_ -is [string] }) -join "`n"
            $existing = $json | ConvertFrom-Json
            if ($existing.transport.type -eq 'stdio' -and [string]::Equals($existing.transport.command, $Sidecar, [StringComparison]::OrdinalIgnoreCase)) {
                Write-Host 'Codex already has the Cypher MCP server registered.'
            } else {
                Write-Warning 'Codex already has a different server named cypher. Its configuration was preserved; see codex-mcp.toml for this installation.'
            }
            return
        }
        if (($output -join "`n") -notmatch "No MCP server named 'cypher' found") {
            throw 'Could not inspect the existing Codex MCP configuration.'
        }
        $ErrorActionPreference = 'Continue'
        & $cli mcp add cypher -- $Sidecar 2>&1 | Out-Null
        $status = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($status -ne 0) { throw 'Codex could not register the Cypher MCP server.' }
        Write-Host 'Registered Cypher as a global Codex MCP server.'
    } finally {
        if ($null -eq $previousHome) { Remove-Item Env:CODEX_HOME -ErrorAction SilentlyContinue }
        else { $env:CODEX_HOME = $previousHome }
    }
}
$InstallDir = [IO.Path]::GetFullPath($InstallDir)
$parent = Split-Path -Parent $InstallDir
if (-not $parent -or $InstallDir -eq $parent) { throw 'Choose a dedicated installation directory.' }
if (-not (Test-Path -LiteralPath $Payload -PathType Leaf)) { throw 'Cypher installation payload is missing.' }
New-Item -ItemType Directory -Force -Path $parent | Out-Null
$stage = Join-Path $parent ('.cypher-stage-' + [Guid]::NewGuid().ToString('N'))
$backup = Join-Path $parent ('.cypher-backup-' + [Guid]::NewGuid().ToString('N'))
foreach ($candidate in @($stage, $backup)) {
    if ((Split-Path -Parent ([IO.Path]::GetFullPath($candidate))) -ne $parent) { throw 'Invalid installation staging path.' }
}
$hadInstall = Test-Path -LiteralPath $InstallDir
if ($hadInstall -and -not (Test-Path -LiteralPath (Join-Path $InstallDir 'cypher-viewer.exe'))) {
    if (Get-ChildItem -LiteralPath $InstallDir -Force | Select-Object -First 1) { throw 'The selected folder is not an existing Cypher installation.' }
}
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($Payload, $stage)
    foreach ($file in @('cypher-viewer.exe','cypher-mcp.exe','tailslide.exe','LICENSE','README.md','docs/QUICKSTART.md','docs/MCP.md','docs/TAILSLIDE.md','docs/UPDATES.md','assets/tailslide/LICENSE')) {
        if (-not (Test-Path -LiteralPath (Join-Path $stage $file) -PathType Leaf)) { throw "Missing payload file: $file" }
    }
    if ($hadInstall) { Move-Item -LiteralPath $InstallDir -Destination $backup }
    try { Move-Item -LiteralPath $stage -Destination $InstallDir } catch {
        if ($hadInstall -and (Test-Path -LiteralPath $backup) -and -not (Test-Path -LiteralPath $InstallDir)) {
            Move-Item -LiteralPath $backup -Destination $InstallDir
        }
        throw
    }
    $viewer = Join-Path $InstallDir 'cypher-viewer.exe'
    $sidecar = Join-Path $InstallDir 'cypher-mcp.exe'
    $clientConfig = @{ mcpServers = @{ cypher = @{ command = $sidecar; args = @() } } } | ConvertTo-Json -Depth 6
    [IO.File]::WriteAllText((Join-Path $InstallDir 'mcp.json'), $clientConfig, [Text.UTF8Encoding]::new($false))
    $tomlPath = $sidecar.Replace('\','\\')
    $toml = "[mcp_servers.cypher]`ncommand = `"$tomlPath`"`nargs = []`n"
    [IO.File]::WriteAllText((Join-Path $InstallDir 'codex-mcp.toml'), $toml, [Text.UTF8Encoding]::new($false))
    if (-not $SkipCodexRegistration) {
        try { Register-CodexMcp -Sidecar $sidecar -IsolatedHome $CodexHome }
        catch {
            if ($CodexHome) { throw }
            Write-Warning "Automatic Codex registration unavailable. Use the installed codex-mcp.toml snippet or register cypher-mcp.exe with the Codex CLI. $($_.Exception.Message)"
        }
    }
    if (-not $NoShortcuts) {
        $programs = [Environment]::GetFolderPath('Programs')
        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut((Join-Path $programs 'Cypher Viewer.lnk'))
        $shortcut.TargetPath = $viewer
        $shortcut.Arguments = '--mcp-api'
        $shortcut.WorkingDirectory = $InstallDir
        $shortcut.IconLocation = "$viewer,0"
        $shortcut.Save()
    }
    Write-Host "Cypher Viewer and its MCP sidecar installed in $InstallDir"
    if ($hadInstall -and (Test-Path -LiteralPath $backup)) { Write-Host "Previous installation retained at $backup" }
    if (-not $NoLaunch) { Start-Process -FilePath $viewer -ArgumentList '--mcp-api' -WorkingDirectory $InstallDir }
} finally {
    if (Test-Path -LiteralPath $stage) {
        $resolved = (Resolve-Path -LiteralPath $stage).Path
        if ($resolved -eq $stage -and (Split-Path -Parent $resolved) -eq $parent) { Remove-Item -LiteralPath $resolved -Recurse -Force }
    }
}
