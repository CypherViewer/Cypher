<#
.SYNOPSIS
    Launch an isolated offline demo or explicitly authorized live Cypher account from a task's matching binaries.
    Returns a manifest of the verified MCP target and its isolated state root.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$ViewerExecutable,
    [Parameter(Mandatory)][string]$SidecarExecutable,
    [ValidateRange(1,500)][int]$FpsLimit = 30,
    [ValidateRange(10,300)][int]$ReadyTimeoutSeconds = 90,
    [hashtable]$Scenario = @{},
    [ValidatePattern('^[A-Za-z0-9_.-]+( [A-Za-z0-9_.-]+)?$')][string]$LiveAccount
)

$ErrorActionPreference = 'Stop'
$live = -not [string]::IsNullOrWhiteSpace($LiveAccount)
if ($live -and $Scenario.Count -gt 0) { throw 'Offline scenario options cannot be used for a live session.' }
$expectedSession = if ($live) { 'logged_in' } else { 'demo' }
$PSNativeCommandUseErrorActionPreference = $false
$viewerPath = (Resolve-Path -LiteralPath $ViewerExecutable).Path
$sidecarPath = (Resolve-Path -LiteralPath $SidecarExecutable).Path
foreach ($path in @($viewerPath, $sidecarPath)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Expected executable file: $path"
    }
}
$slug = ($Name -replace '[^A-Za-z0-9_-]', '-').Trim('-','_')
if (-not $slug) { $slug = 'demo' }
$slug = $slug.Substring(0, [Math]::Min(12, $slug.Length))
$profile = "test-$slug-$([guid]::NewGuid().ToString('N').Substring(0, 12))"
$worktree = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$sessions = Join-Path $worktree $(if ($live) { '.scratch/live-sessions' } else { '.scratch/demo-sessions' })
New-Item -ItemType Directory -Path $sessions -Force | Out-Null
$root = (New-Item -ItemType Directory -Path (Join-Path $sessions $profile)).FullName
$discovery = (New-Item -ItemType Directory -Path (Join-Path $root 'discovery')).FullName
$temp = (New-Item -ItemType Directory -Path (Join-Path $root 'tmp')).FullName

$launch = [System.Diagnostics.ProcessStartInfo]::new()
$launch.FileName = $viewerPath
$launch.WorkingDirectory = Split-Path -Parent $viewerPath
$launch.UseShellExecute = $false
foreach ($argument in @('--profile', $profile, '--title', "Test $profile [AUTOMATION - DO NOT TOUCH]", '--mcp-api', '--fps-limit', "$FpsLimit")) {
    $launch.ArgumentList.Add($argument)
}

# Do not inherit another task's scenario or capture destination.
foreach ($variable in @($launch.Environment.Keys)) {
    if ($variable -eq 'AURORA_DEMO' -or $variable -eq 'CYPHER_TEST_ACCOUNT' -or $variable -like 'AURORA_DEMO_*' -or $variable -like 'AURORA_CAPTURE*' -or $variable -like 'AURORA_UPDATE_*') {
        $null = $launch.Environment.Remove($variable)
    }
}
foreach ($variable in $Scenario.Keys) {
    if ($variable -notlike 'AURORA_DEMO_*' -or $variable -eq 'AURORA_DEMO_CRASH_DIR') {
        throw "Scenario key is not an isolated demo option: $variable"
    }
    $launch.Environment[$variable] = [string]$Scenario[$variable]
}
if ($live) {
    $parts = $LiveAccount.Split(' ', 2)
    $first = $parts[0]
    $last = if ($parts.Count -eq 2) { $parts[1] } else { 'Resident' }
    $savedAccount = if ($last -ieq 'Resident') { $first } else { "$first $last" }
    [IO.File]::WriteAllText((Join-Path $root '.cypher-live-test'), $savedAccount)
    $launch.Environment['CYPHER_TEST_ACCOUNT'] = $savedAccount
    foreach ($argument in @('--login', $first, $last, '--loginuri', 'https://login.agni.lindenlab.com/cgi-bin/login.cgi')) { $launch.ArgumentList.Add($argument) }
} else {
    $launch.Environment['AURORA_DEMO'] = '1'
}
$launch.Environment['CYPHER_TEST_ROOT'] = $root
$launch.Environment['CYPHER_MCP_DISCOVERY'] = $discovery
foreach ($variable in @('TEMP', 'TMP', 'TMPDIR')) {
    $launch.Environment[$variable] = $temp
}

$viewer = [System.Diagnostics.Process]::Start($launch)
try {
    $sidecarArguments = @('--viewer-pid', [string]$viewer.Id, '--discovery', $discovery)
    $deadline = [DateTime]::UtcNow.AddSeconds($ReadyTimeoutSeconds)
    $diagnosis = $null
    $lastSession = 'discovery not available'
    do {
        if ($viewer.HasExited) { throw "Demo viewer exited with code $($viewer.ExitCode)." }
        if (Test-Path -LiteralPath (Join-Path $discovery "cypher-mcp-$($viewer.Id).json")) {
            $raw = & $sidecarPath '--diagnose' @sidecarArguments
            if ($LASTEXITCODE -eq 0) {
                $diagnosis = $raw | ConvertFrom-Json
                $lastSession = "session=$($diagnosis.session), login_bound=$($diagnosis.login_bound), inventory_usable=$($diagnosis.inventory_usable)"
                if ($diagnosis.ok -and $diagnosis.viewer_pid -eq $viewer.Id -and
                    $diagnosis.profile -eq $profile -and $diagnosis.session -eq $expectedSession -and
                    $diagnosis.login_bound -and $diagnosis.inventory_usable -and
                    @($diagnosis.missing_capabilities).Count -eq 0) {
                    break
                }
            }
        }
        $diagnosis = $null
        Start-Sleep -Milliseconds 500
    } while ([DateTime]::UtcNow -lt $deadline)
    if (-not $diagnosis) { throw "Timed out waiting for the matching isolated MCP session ($lastSession)." }

    $request = '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"viewer_status","arguments":{}}}'
    $reply = $request | & $sidecarPath @sidecarArguments | ConvertFrom-Json
    $status = $reply.result.structuredContent
    if ($reply.result.isError -or $status.session -ne $expectedSession -or $status.profile -ne $profile -or
        -not $status.viewer_session -or ($live -and (-not $status.isolated_live -or $status.character -ine $savedAccount)) -or
        (-not $live -and -not $status.isolated_demo)) {
        throw 'MCP did not confirm the exact isolated session and account.'
    }

    $manifest = [ordered]@{
        root = $root
        profile = $profile
        viewer_pid = $viewer.Id
        viewer_session = $status.viewer_session
        viewer_executable = $viewerPath
        sidecar_executable = $sidecarPath
        sidecar_arguments = $sidecarArguments
        sidecar_environment = @{ TEMP = $temp; TMP = $temp; TMPDIR = $temp }
        started_utc = $viewer.StartTime.ToUniversalTime().ToString('o')
    }
    $manifestPath = Join-Path $root 'session.json'
    $manifest | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $manifestPath -Encoding utf8
    [pscustomobject]$manifest
} catch {
    # Only the process object created above can be stopped here. Preserve
    # isolated logs and crash files for diagnosis.
    if (-not $viewer.HasExited) { $viewer.Kill() }
    throw
}

