param(
    [string]$SourceDirectory = '',
    [string]$BuildDirectory = '',
    [string]$OutputDirectory = ''
)
$ErrorActionPreference = 'Stop'
$repository = 'https://github.com/secondlife/tailslide.git'
$revision = 'f950e066863f215c2d22c66fc9498b12d4387b7f'
$root = Split-Path -Parent $PSScriptRoot
$buildRoot = Join-Path $root 'target/tailslide-build'
if (!$BuildDirectory) { $BuildDirectory = Join-Path $buildRoot 'build' }
if (!$OutputDirectory) { $OutputDirectory = Join-Path $root 'target/tailslide' }
$BuildDirectory = [IO.Path]::GetFullPath($BuildDirectory)
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $buildRoot, $OutputDirectory | Out-Null

function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program exited with code $LASTEXITCODE" }
}

# Reuse the pinned checkout, or a developer-supplied checkout at exactly that revision.
# Installation never downloads or builds the compiler.
if (!$SourceDirectory) {
    $SourceDirectory = Join-Path $buildRoot 'source'
    if (!(Test-Path -LiteralPath (Join-Path $SourceDirectory '.git'))) {
        Invoke-Checked git @('init', $SourceDirectory)
        Invoke-Checked git @('-C', $SourceDirectory, 'remote', 'add', 'origin', $repository)
        Invoke-Checked git @('-C', $SourceDirectory, 'fetch', '--depth', '1', 'origin', $revision)
        Invoke-Checked git @('-C', $SourceDirectory, 'checkout', '--detach', $revision)
    }
}
$SourceDirectory = [IO.Path]::GetFullPath($SourceDirectory)
$head = & git -C $SourceDirectory rev-parse HEAD
if ($LASTEXITCODE -ne 0 -or $head -ne $revision) { throw "Tailslide source must be pinned to $revision" }
Invoke-Checked git @('-C', $SourceDirectory, 'diff', '--quiet', 'HEAD', '--')

# Upstream checks in generated parser and scanner sources. No Flex/Bison
# dependency or compiler tooling is required by the installed executable.
$configure = @('-S', $SourceDirectory, '-B', $BuildDirectory,
    '-DTAILSLIDE_BUILD_TESTS=OFF', '-DTAILSLIDE_BUILD_CLI=ON', '-DTAILSLIDE_SKIP_GEN=ON',
    '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW', '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
    "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY=$OutputDirectory", "-DCMAKE_RUNTIME_OUTPUT_DIRECTORY_RELEASE=$OutputDirectory")
Invoke-Checked cmake $configure
Invoke-Checked cmake @('--build', $BuildDirectory, '--config', 'Release', '--target', 'tailslide_cli', '--parallel', '4')
$exe = Join-Path $OutputDirectory $(if ($env:OS -eq 'Windows_NT') { 'tailslide.exe' } else { 'tailslide' })
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'The Tailslide CLI was not produced' }

Copy-Item -LiteralPath (Join-Path $SourceDirectory 'LICENSE'), (Join-Path $SourceDirectory 'NOTICE.txt') -Destination $OutputDirectory -Force
# Third-party code that actually ships in the CLI. Keep the complete notices
# from the pinned source, including the Bison parser skeleton exception.
$notices = foreach ($file in @('extern/cxxopt.hh', 'libtailslide/bitstream.hh', 'libtailslide/portable_endian.hh', 'libtailslide/lslmini.tab.cc')) {
    $content = Get-Content -LiteralPath (Join-Path $SourceDirectory $file) -Raw
    "--- $file ---"
    if ($file -eq 'libtailslide/portable_endian.hh') {
        ($content -split "`r?`n" | Where-Object { $_ -like '//*' }) -join "`n"
    } else {
        # The parser has several consecutive licence/exception comment blocks.
        if ($file -eq 'libtailslide/lslmini.tab.cc') {
            ($content -split "(?m)^#" | Select-Object -First 1).Trim()
        } else {
            [regex]::Match($content, '(?s)/\*.*?\*/').Value
        }
    }
}
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'THIRD-PARTY-NOTICES.txt'), ($notices -join "`n`n"), [Text.UTF8Encoding]::new($false))
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'REVISION.txt'), "$repository`n$revision`n", [Text.UTF8Encoding]::new($false))
Invoke-Checked $exe @('--version')
Write-Host "Tailslide $revision built at $exe"
