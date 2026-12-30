param(
    [Parameter(Mandatory)] [string] $Window,
    [Parameter(Mandatory)] [string] $Rootfs,
    [Parameter(Mandatory)] [string] $Shots
)
$ErrorActionPreference = 'Stop'
$env:WSL_UTF8 = '1'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
New-Item -ItemType Directory -Force $Shots | Out-Null
$released = Join-Path (New-Item -ItemType Directory -Force (Join-Path $env:TEMP 'downloads')) 'VEGA.exe'
Copy-Item $Window $released

function Save-Screen([string] $Name) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
    $picture.Save((Join-Path $Shots "$Name.png"))
}

function Wait-Until([string] $What, [scriptblock] $Holds) {
    $deadline = (Get-Date).AddMinutes(3)
    while ((Get-Date) -lt $deadline) {
        $found = try { & $Holds } catch { $null }
        if ($found) { return $found }
        Start-Sleep -Milliseconds 500
    }
    Save-Screen 'failed'
    "the window says: $(Read-Window)" | Out-Host
    wsl -e sh -c 'ls -la ~ ~/.config/vega ~/.local/share/vega; ps -eo args' | Out-Host
    "WSL gives the path: $(wsl -e sh -lc 'wslpath -w ~/.config')" | Out-Host
    if ($address) {
        try { "Windows gets from VEGA: $((Measure-Command { $script:answer = Invoke-WebRequest $address }).TotalMilliseconds) ms, $($script:answer.StatusCode)" | Out-Host } catch { "Windows gets from VEGA: $_" | Out-Host }
        try { "Rust reads: $([System.IO.File]::ReadAllText('\\wsl.localhost\Ubuntu\home\ada\.config\vega\window-url').Length) characters" | Out-Host } catch { "it cannot be read: $_" | Out-Host }
    }
    throw "$What did not come"
}

function Read-Window {
    if ($app.HasExited) { return 'nothing, it is closed' }
    $app.Refresh()
    $shown = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $all = $shown.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    ($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | '
}

Write-Output '== a Windows without a Linux'
$app = Start-Process $released -PassThru
Wait-Until 'what to run' { Read-Window | Where-Object { $_ -match 'VEGA cannot start' -and $_ -match 'wsl --install' } }
Save-Screen 'no-ubuntu'
$app.CloseMainWindow() | Out-Null
$app.WaitForExit(20000) | Out-Null

Write-Output '== Ubuntu, without a VEGA'
wsl --set-default-version 1
wsl --import Ubuntu C:\ubuntu $Rootfs --version 1
if ($LASTEXITCODE) { throw 'Ubuntu was not imported' }
wsl -d Ubuntu -u root -e sh -c 'useradd -m -s /bin/bash ada && printf "[user]\ndefault=ada\n" >/etc/wsl.conf'
wsl --terminate Ubuntu
$app = Start-Process $released -PassThru
$address = Wait-Until 'the address of VEGA' {
    Get-Content '\\wsl.localhost\Ubuntu\home\ada\.config\vega\window-url' | Select-Object -First 1
}
Write-Output "its address has $($address.Length) characters"
Wait-Until 'the first screen of VEGA in the window' { Read-Window | Where-Object { $_ -match 'Set up' } }
Start-Sleep 3
Save-Screen 'first-screen'
wsl -e sh -c 'ls -l ~/.local/bin; ps -eo args | grep -v grep | grep vega'

function Close-Window {
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(20000)) { throw 'the window did not close' }
    Wait-Until 'the end of vega start' {
        -not (wsl -e sh -c 'ps -eo args | grep "vega star[t]" || true')
    } | Out-Null
    Write-Output 'vega start ended with its window'
}

Write-Output '== the window is closed'
Close-Window

Write-Output '== it is opened again, with VEGA installed'
$app = Start-Process $released -PassThru
Wait-Until 'the first screen again' { Read-Window | Where-Object { $_ -match 'Set up' } } | Out-Null
Close-Window
