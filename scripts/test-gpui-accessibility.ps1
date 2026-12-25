# Activate Windows UI Automation for this smoke window only. The application
# checks its own AccessKit tree. Never print UI values or traverse the desktop.
param(
    [string] $Binary = (Join-Path $PSScriptRoot "../desktop-gpui/target/debug/qterm-desktop.exe")
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = (Resolve-Path -LiteralPath $Binary).Path
$start.Arguments = "--smoke"
$start.UseShellExecute = $false
$start.EnvironmentVariables["QTERM_SMOKE_SCENE"] = "accessibility"
$app = [System.Diagnostics.Process]::Start($start)
try {
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $activated = $false
    while (-not $app.WaitForExit(125)) {
        if ($timer.Elapsed.TotalSeconds -gt 90) { throw "Window test timed out" }
        $app.Refresh()
        $hwnd = $app.MainWindowHandle
        if ($hwnd -eq [IntPtr]::Zero) { continue }
        try {
            $top = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
            if ($null -eq $top -or $top.Current.ProcessId -ne $app.Id) { continue }
            $first = [System.Windows.Automation.TreeWalker]::RawViewWalker.GetFirstChild($top)
            if ($null -ne $first) { $activated = $true }
        } catch [System.Windows.Automation.ElementNotAvailableException] {
            # Window removal may race the final poll.
            continue
        }
    }
    if ($app.ExitCode -ne 0 -or -not $activated) {
        throw "Native accessibility probe failed, exit code $($app.ExitCode)"
    }
    Write-Output "PASS: Windows UI Automation activated the native tree, lock and password assertions passed."
} finally {
    if (-not $app.HasExited) {
        $app.Kill()
        $app.WaitForExit()
    }
    $app.Dispose()
}
