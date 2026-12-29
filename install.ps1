# Install VEGA into a Fleet v3 store as a Task (default `vega`), or take it out.
# Safe to run again: it changes only what is missing. Mirrors install.sh.
param(
    [string]$Config,
    [string]$Harness,
    [string]$Workers,
    [string]$Name = 'vega',
    [string]$Plans,
    [switch]$Uninstall,
    [switch]$Help
)
$ErrorActionPreference = 'Stop'

if ($Help) {
    @'
Usage: ./install.ps1 [-Config PATH] [-Harness NAME] [-Workers NAME] [-Name NAME] [-Plans VALUE]
       ./install.ps1 -Uninstall [-Config PATH] [-Name NAME]

  -Config PATH   Fleet config to install into (else FLEET_CONFIG, then
                 Fleet's per-user config, which `fleet init` writes if absent)
  -Harness NAME  The coding agent VEGA runs (default: the first one
                 `fleet doctor` finds on PATH). `vega` runs VEGA's own
                 program, which must be on PATH; this adds its harness
                 profile beside the config, and workers run claude, or
                 else the first coding agent found
  -Workers NAME  The harness VEGA's workers run (default: as above)
  -Name NAME     The Task VEGA runs as (default: vega). Another name
                 installs a second VEGA beside the first, on the same store
  -Plans VALUE   What makes the plans of its workers: thurstack, plan-mode,
                 skill:NAME, files:GLOB or none (default: thurstack when the
                 workers have its skills, else none)
  -Uninstall     Delete the Task; this checkout and its files stay

To change the agent or the workers' harness, or to go back from VEGA's own
program to a coding agent: -Uninstall, then install again with the -Harness you want.
'@
    exit 0
}

function Die([string]$Message) {
    [Console]::Error.WriteLine("install.ps1: $Message")
    exit 1
}

# Runs fleet; returns its exit code and its output as one string.
function Fleet([string[]]$Arguments, [string]$Stdin) {
    $info = [System.Diagnostics.ProcessStartInfo]::new($script:fleet)
    foreach ($a in $Arguments) { $info.ArgumentList.Add($a) }
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $p = [System.Diagnostics.Process]::Start($info)
    if ($Stdin) { $p.StandardInput.Write($Stdin) }
    $p.StandardInput.Close()
    $err = $p.StandardError.ReadToEndAsync()
    $out = $p.StandardOutput.ReadToEnd()
    $p.WaitForExit()
    [pscustomobject]@{ Code = $p.ExitCode; Out = $out; Err = $err.Result }
}

if ($Name -cnotmatch '\A[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?\z') {
    Die "'$Name' is not a Fleet Task name: use 1-253 lowercase letters, digits, '-' or '.', starting and ending with a letter or digit"
}

if ($Plans -and $Plans -cnotmatch '\A(thurstack|plan-mode|none|skill:(?!(\S*/)?\.\.(/|\z))[A-Za-z0-9._:/-]+|files:(?!/)(?!(\S*/)?\.\.(/|\z))[A-Za-z0-9._/*?-]+)\z') {
    Die "-Plans takes thurstack, plan-mode, skill:NAME, files:GLOB inside the repository, or none, not '$Plans'"
}

$here = $PSScriptRoot
$fleetCmd = Get-Command fleet -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $fleetCmd) { Die 'fleet is not on PATH: install Fleet v3 first (see README.md)' }
$script:fleet = $fleetCmd.Source
if (-not (Get-Command jq -CommandType Application -ErrorAction SilentlyContinue)) {
    Die "jq is not on PATH: install jq; VEGA's skills use it too"
}

$r = Fleet @('version', '--json')
if ($r.Code -ne 0) { Die 'fleet version --json failed: install Fleet v3' }
try { $version = $r.Out | ConvertFrom-Json } catch { $version = $null }
if (-not $version -or -not ($version.runtimeProtocol -ge 2) -or
    $version.apiVersions -notcontains 'fleet/v1alpha1' -or $version.kinds -notcontains 'Task') {
    $v = if ($version.version) { $version.version } else { 'unknown' }
    Die "$script:fleet is not Fleet v3 ($v): install Fleet v3 (see README.md)"
}

# Fleet's own selection: -Config, then FLEET_CONFIG, then the per-user file.
$named = if ($Config) { $Config } elseif ($env:FLEET_CONFIG) { $env:FLEET_CONFIG } else { '' }
if ($named) {
    $Config = $named
} elseif ($IsWindows -or $env:OS -eq 'Windows_NT') {
    $Config = Join-Path $env:APPDATA 'fleet\config.toml'
} elseif ($env:XDG_CONFIG_HOME) {
    $Config = Join-Path $env:XDG_CONFIG_HOME 'fleet/config.toml'
} else {
    $Config = Join-Path $HOME '.config/fleet/config.toml'
}
$Config = [System.IO.Path]::GetFullPath($Config, (Get-Location).Path)

function Get-Vega {
    $r = Fleet @('--config', $Config, 'get', 'task', $Name)
    if ($r.Code -eq 0) { return $r.Out | ConvertFrom-Json }
    if ($r.Code -eq 3) { return $null }
    Die $r.Err.Trim()
}

if ($Uninstall) {
    if (-not (Test-Path -LiteralPath $Config -PathType Leaf) -or -not (Get-Vega)) {
        Write-Output "VEGA is not installed in $Config as the Task $Name."
        exit 0
    }
    $r = Fleet @('--config', $Config, 'delete', 'task', $Name)
    if ($r.Code -ne 0) { Die $r.Err.Trim() }
    Write-Output "Removing the Task $Name from ${Config}."
    Write-Output 'fleet up releases its session once its agent is at rest: finish or exit it in thurbox.'
    Write-Output 'Its worker Tasks keep running; this checkout stays.'
    exit 0
}

if ($Harness -ceq 'vega' -and $IsMacOS) {
    Die "VEGA's own program does not support macOS yet: it is released for Linux and Windows. Nothing was changed. Run this without -Harness vega to keep a coding agent as VEGA"
}
if ($Harness -ceq 'vega' -and -not (Get-Command vega -CommandType Application -ErrorAction SilentlyContinue)) {
    Die @"
vega is not on PATH: download it for your system from
  https://github.com/Thurbeen/vega/releases
or build it here with cargo build --release -p vega, put it on PATH and run this again
"@
}

$r = if ($named) { Fleet @('--config', $Config, 'init') } else { Fleet @('init') }
if ($r.Code -ne 0) { Die ($r.Out + $r.Err).Trim() }

$doctor = $null
try { $doctor = (Fleet @('--config', $Config, 'doctor', '--json')).Out | ConvertFrom-Json } catch {}
$harnessChecks = @($doctor.checks | Where-Object { $_.area -eq 'harness' })
if (-not $Harness) {
    $Harness = ($harnessChecks | Where-Object { $_.level -eq 'ok' } | Select-Object -First 1).name
    if (-not $Harness) { Die 'no coding agent found on PATH: install and log in to one, or pass -Harness' }
}
$known = $version
$r = Fleet @('--config', $Config, 'version', '--json')
if ($r.Code -eq 0) { $known = $r.Out | ConvertFrom-Json }
function Assert-Harness([string]$Wanted) {
    if ($Wanted -cne 'vega' -and $known.harnesses -cnotcontains $Wanted) {
        Die "Fleet has no harness '$Wanted'; it knows: $($known.harnesses -join ', ')"
    }
    $missing = $harnessChecks | Where-Object { $_.name -eq $Wanted -and $_.level -ne 'ok' } | Select-Object -First 1
    if ($missing) {
        $hint = if ($missing.hint) { ": $($missing.hint)" } else { '' }
        Die "harness ${Wanted}: $($missing.detail)$hint"
    }
}
Assert-Harness $Harness
if ($Workers -ceq 'vega') { Die "workers never run vega: name a coding agent's harness" }
$told = $Workers
if ($told) { Assert-Harness $told } else { $Workers = $Harness }
$ours = Join-Path $here 'crates/vega/harness/vega.toml'
$profilePath = ''
$profiled = ''
if ($Harness -ceq 'vega') {
    $found = @($harnessChecks | Where-Object { $_.level -eq 'ok' -and $_.name -cne 'vega' } | ForEach-Object { $_.name })
    if (-not $told) { $Workers = if ($found -ccontains 'claude') { 'claude' } else { $found | Select-Object -First 1 } }
    if (-not $workers) { Die "no coding agent found on PATH for VEGA's workers: install and log in to one" }
    $profilePath = Join-Path (Join-Path (Split-Path -Parent $Config) 'harnesses') 'vega.toml'
    if ((Test-Path -LiteralPath $profilePath -PathType Leaf) -and
        (Get-FileHash -LiteralPath $ours).Hash -ne (Get-FileHash -LiteralPath $profilePath).Hash) {
        Die "$profilePath is not this checkout's crates/vega/harness/vega.toml: copy that file over it, or remove it, and run this again"
    }
}

$workersFile = Join-Path (Split-Path -Parent $Config) "harnesses/$Workers.toml"
function Get-ProfileValue([string]$Key) {
    if (-not (Test-Path -LiteralPath $workersFile -PathType Leaf)) { return '' }
    $found = Get-Content -LiteralPath $workersFile | Where-Object { $_ -notmatch '^\s*#' } |
        Select-String -Pattern "(?:^|[{,\s`"'])$Key[`"']?\s*=\s*[`"']([^`"']*)[`"']" | Select-Object -First 1
    if ($found) { return $found.Matches[0].Groups[1].Value }
    return ''
}
$agentFolder = Get-ProfileValue 'CLAUDE_CONFIG_DIR'
if (-not $agentFolder) {
    $isClaude = $Workers -ceq 'claude' -or (Get-ProfileValue 'program') -cmatch '(^|[/\\])claude(\.exe)?$'
    $agentFolder = Join-Path $HOME $(if ($isClaude) { '.claude' } else { '.agents' })
}
$defaultPlans = 'none'
$proposed = ''
$absent = 'thurstack', 'fleet-worker' | Where-Object {
    -not (Test-Path -LiteralPath (Join-Path $agentFolder "skills/$_/SKILL.md") -PathType Leaf)
}
if (-not $absent) {
    $defaultPlans = 'thurstack'
    $proposed = 'thurstack'
} else {
    $planners = @(Get-ChildItem -Path (Join-Path $agentFolder 'skills/*/SKILL.md') -ErrorAction SilentlyContinue |
        ForEach-Object { $_.Directory.Name } | Sort-Object)
    $planners += @(Get-ChildItem -Path (Join-Path $agentFolder 'commands/*.md') -ErrorAction SilentlyContinue |
        ForEach-Object { $_.BaseName } | Sort-Object)
    $planner = $planners | Where-Object {
        $_ -match '\A[A-Za-z0-9._-]+\z' -and $_ -match '(\A|[._-])(plans?|planner|planning|specs?)([._-]|\z)'
    } | Select-Object -First 1
    if ($planner) { $proposed = "skill:$planner" }
}

$harnessFile = Join-Path (Split-Path -Parent $Config) "harnesses/$Harness.toml"
$serves = $Harness -ceq 'vega' -or ((Test-Path -LiteralPath $harnessFile -PathType Leaf) -and
    (Select-String -LiteralPath $harnessFile -Pattern '^\s*program\s*=\s*"([^"]*[/\\])?vega(\.exe)?"' -Quiet))

$added = @()
if (-not (Select-String -LiteralPath $Config -Pattern '^\s*(\[forge\.hosts|hosts\s*=|forge\.hosts)' -Quiet)) {
    $hosts = ''
    foreach ($h in @(@('github.com', 'github', 'gh'), @('gitlab.com', 'gitlab', 'glab'))) {
        if (Get-Command $h[2] -CommandType Application -ErrorAction SilentlyContinue) {
            $hosts += "`"$($h[0])`" = { kind = `"$($h[1])`", cli = `"$($h[2])`" }`n"
            $added += $h[0]
        }
    }
    if ($hosts) {
        $candidate = "$Config.vega.$PID"
        Copy-Item -LiteralPath $Config -Destination $candidate
        [System.IO.File]::AppendAllText($candidate, "`n[forge.hosts]`n$hosts")
        $r = Fleet @('--config', $candidate, 'list', 'task', '--json')
        if ($r.Code -ne 0) {
            Remove-Item -LiteralPath $candidate
            Die "adding [forge.hosts] to $Config failed: $($r.Err.Trim())"
        }
        Move-Item -LiteralPath $candidate -Destination $Config -Force
    }
}

$workspaceDir = Join-Path $here 'workspace'
$manifest = Get-Content -Raw -LiteralPath (Join-Path $here 'tasks/vega.json') | ConvertFrom-Json
function Set-Owner($Metadata) {
    if (-not $Metadata.labels) {
        $Metadata | Add-Member -NotePropertyName labels -NotePropertyValue ([pscustomobject]@{}) -Force
    }
    $Metadata.labels | Add-Member -NotePropertyName 'vega.fleet.dev/by' -NotePropertyValue $Name -Force
}

function Set-Planner($Metadata, [string]$Value) {
    $Metadata.labels | Add-Member -NotePropertyName 'vega.fleet.dev/plans-with' -NotePropertyValue $Value -Force
}

$manifest.metadata.name = $Name
Set-Owner $manifest.metadata
Set-Planner $manifest.metadata $(if ($Plans) { $Plans } else { $defaultPlans })
$manifest.spec.harness = $Harness
$manifest.spec.workspace = @([System.Uri]::new($workspaceDir, [System.UriKind]::Absolute).AbsoluteUri)
$wanted = [ordered]@{ FLEET_CONFIG = $Config }
if ($Harness -cne $Workers) { $wanted.VEGA_WORKER_HARNESS = $Workers }
$manifest.spec | Add-Member -NotePropertyName env -NotePropertyValue $wanted -Force
if ($serves) { $manifest.spec | Add-Member -NotePropertyName keepAlive -NotePropertyValue $true -Force }

function Add-Profile {
    if (-not $profilePath -or (Test-Path -LiteralPath $profilePath -PathType Leaf)) { return }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $profilePath) | Out-Null
    Copy-Item -LiteralPath $ours -Destination $profilePath
    $known = $null
    try { $known = (Fleet @('--config', $Config, 'version', '--json')).Out | ConvertFrom-Json } catch {}
    if (-not $known -or $known.harnesses -notcontains 'vega') {
        Remove-Item -LiteralPath $profilePath
        Die "this Fleet does not take VEGA's harness profile: update Fleet (see README.md)"
    }
    $script:profiled = $profilePath
}

function Test-FleetUp {
    try { return ((Fleet @('--config', $Config, 'version', '--json')).Out | ConvertFrom-Json).manager.held -eq $true } catch { return $false }
}

function Show-Spec($Value) {
    if ($null -eq $Value) { return 'none' }
    if ($Value -is [array]) { return $Value -join ', ' }
    if ($Value -is [System.Management.Automation.PSCustomObject] -or $Value -is [System.Collections.IDictionary]) {
        $pairs = if ($Value -is [System.Collections.IDictionary]) { $Value.GetEnumerator() } else { $Value.PSObject.Properties }
        return ($pairs | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' '
    }
    return "$Value"
}

$vega = Get-Vega
if ($vega) {
    if ($vega.metadata.deletionTimestamp) {
        $released = @($vega.status.conditions | Where-Object { $_.type -eq 'Released' -and $_.message }) | Select-Object -First 1
        $waitsFor = if ($released) { $released.message } else { 'fleet up has not released its session yet' }
        $why = "VEGA is still being removed from ${Config}: $waitsFor."
        if ($released.reason -eq 'SessionBusy') {
            $why += "`n  Open the session $Name in thurbox, let it finish or exit its agent."
        }
        if (-not (Test-FleetUp)) {
            $why += "`n  fleet up is not running: start it, or thurbox, so it can release the session."
        }
        Die "$why`n  Then run ./install.ps1 again."
    }
    $differs = @('harness', 'workspace', 'env') | Where-Object {
        ($vega.spec.$_ | ConvertTo-Json -Compress -Depth 5) -ne ($manifest.spec.$_ | ConvertTo-Json -Compress -Depth 5)
    } | ForEach-Object { "  ${_}: $(Show-Spec $vega.spec.$_), this run wants $(Show-Spec $manifest.spec.$_)" }
    if ($differs) {
        Die "VEGA is already installed with another setup:`n$($differs -join "`n")`n  Run ./install.ps1 -Uninstall first to replace it."
    }
    Add-Profile
    if (-not $vega.spec.dispatch -or $vega.metadata.labels.'vega.fleet.dev/by' -cne $Name -or
        ($serves -and $vega.spec.keepAlive -ne $true)) {
        $vega.spec.dispatch = $true
        if ($serves) { $vega.spec | Add-Member -NotePropertyName keepAlive -NotePropertyValue $true -Force }
        Set-Owner $vega.metadata
        $vega.PSObject.Properties.Remove('status')
        $r = Fleet @('--config', $Config, 'apply', '-f', '-') ($vega | ConvertTo-Json -Depth 20)
        if ($r.Code -ne 0) { Die $r.Err.Trim() }
    }
    $keptPlans = $vega.metadata.labels.'vega.fleet.dev/plans-with'
    if ($Plans -or -not $keptPlans) {
        if (-not $Plans) { $Plans = $defaultPlans }
        $r = Fleet @('--config', $Config, 'label', 'task', $Name, "vega.fleet.dev/plans-with=$Plans")
        if ($r.Code -ne 0) { Die $r.Err.Trim() }
    } else {
        $Plans = $keptPlans
    }
    Write-Output "VEGA is already installed in $Config."
} else {
    Add-Profile
    $r = Fleet @('--config', $Config, 'apply', '-f', '-', '--create-only') ($manifest | ConvertTo-Json -Depth 20)
    if ($r.Code -ne 0) {
        if ($profiled) { Remove-Item -LiteralPath $profiled }
        Die $r.Err.Trim()
    }
    Write-Output "Installed VEGA in ${Config}: the Task $Name runs $Harness in $workspaceDir."
    if ($Harness -cne $workers) { Write-Output "Its workers run $workers." }
}
if (-not $Plans) { $Plans = $defaultPlans }
if ($Plans -ceq 'thurstack' -and $defaultPlans -cne 'thurstack') {
    Write-Output "Plans: thurstack, once its skills are in $(Join-Path $agentFolder 'skills')."
} elseif ($Plans -cne 'none') {
    Write-Output "Plans: $Plans."
} elseif ($proposed) {
    Write-Output "Plans: none, so your agent plans as it does. To use ${proposed}: fleet --config '$Config' label task $Name 'vega.fleet.dev/plans-with=$proposed'"
} else {
    Write-Output 'Plans: none, so your agent plans as it does.'
}
if ($added) { Write-Output "Added forge hosts to the config: $($added -join ' ')." }
if ($profiled) { Write-Output "Added the harness profile $profiled." }

Write-Output ''
Write-Output 'Talk to VEGA:'
if ($named) { Write-Output "  `$env:FLEET_CONFIG = '$Config'" }
if ($serves) { Write-Output "  the file window-url in VEGA's home holds the address its window reads" }
Write-Output "  thurbox                       # VEGA is the session $Name"
Write-Output "  fleet send $Name `"MESSAGE`"     # or queue a message for it"
if (Test-FleetUp) {
    if ($added) { Write-Output 'Restart fleet up to follow changes on the new forge hosts.' }
} else {
    Write-Output 'Fleet is not running: thurbox starts it, or run fleet up.'
}
