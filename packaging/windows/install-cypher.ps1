[CmdletBinding()]
param(
    [string]$Payload = (Join-Path $PSScriptRoot 'Cypher-payload.zip'),
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Cypher'),
    [switch]$NoShortcuts,
    [switch]$NoLaunch
)
$ErrorActionPreference = 'Stop'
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
    foreach ($file in @('cypher-viewer.exe','cypher-mcp.exe','LICENSE','README.md')) {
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
