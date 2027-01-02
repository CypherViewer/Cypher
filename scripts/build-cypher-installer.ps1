[CmdletBinding()]
param(
    [string]$ViewerExe = (Join-Path $PSScriptRoot '../target/debug/aurora-viewer.exe'),
    [string]$McpExe = (Join-Path $PSScriptRoot '../target/debug/cypher-mcp.exe'),
    [string]$Out = (Join-Path $PSScriptRoot '../dist')
)
$ErrorActionPreference = 'Stop'
$source = Split-Path -Parent $PSScriptRoot
$ViewerExe = (Resolve-Path -LiteralPath $ViewerExe).Path
$McpExe = (Resolve-Path -LiteralPath $McpExe).Path
$Out = [IO.Path]::GetFullPath($Out)
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$staging = Join-Path $Out ('cypher-installer-' + [Guid]::NewGuid().ToString('N'))
$payload = Join-Path $staging 'package'
New-Item -ItemType Directory -Path $staging | Out-Null
try {
    & (Join-Path $PSScriptRoot 'package.ps1') -Exe $ViewerExe -Out $payload -Source $source -McpExe $McpExe
    $original = Join-Path $payload ([IO.Path]::GetFileName($ViewerExe))
    if ([IO.Path]::GetFileName($original) -ne 'cypher-viewer.exe') { Rename-Item -LiteralPath $original -NewName 'cypher-viewer.exe' }
    python -B (Join-Path $PSScriptRoot 'check_update_layout.py') $payload --platform windows
    if ($LASTEXITCODE -ne 0) { throw '0.2.0 updater compatibility check failed.' }
    $zip = Join-Path $staging 'Cypher-payload.zip'
    Compress-Archive -Path (Join-Path $payload '*') -DestinationPath $zip -CompressionLevel Optimal
    $installer = Join-Path $Out 'Cypher-Setup.exe'
    $compiler = Join-Path $env:SystemRoot 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
    if (-not (Test-Path -LiteralPath $compiler)) { throw 'Windows .NET Framework C# compiler is required to create the installer.' }
    $stub = Join-Path $source 'packaging/windows/CypherSetup.cs'
    $installScript = Join-Path $source 'packaging/windows/install-cypher.ps1'
    $icon = Join-Path $source 'assets/branding/cypher.ico'
    & $compiler /nologo /optimize+ /target:winexe /platform:anycpu /reference:System.Windows.Forms.dll /reference:System.Drawing.dll ("/out:$installer") ("/win32icon:$icon") ("/resource:$zip,Cypher.payload.zip") ("/resource:$installScript,Cypher.install.ps1") $stub
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $installer -PathType Leaf)) { throw 'Windows installer generation failed.' }
    Copy-Item -LiteralPath $zip -Destination (Join-Path $Out 'Cypher-payload.zip') -Force
    Write-Host "Installer: $installer"
} finally {
    if (Test-Path -LiteralPath $staging) {
        $resolved = (Resolve-Path -LiteralPath $staging).Path
        if ($resolved -eq $staging -and (Split-Path -Parent $resolved) -eq $Out) { Remove-Item -LiteralPath $resolved -Recurse -Force }
    }
}
