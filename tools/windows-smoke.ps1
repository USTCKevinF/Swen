# Run only on a fresh, disposable GitHub-hosted Windows desktop.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:SWEN_RUNNER -ne 'github-hosted') {
    throw 'This smoke test requires a GitHub-hosted Windows runner.'
}

# The built-in Windows PowerShell has UIAutomationClient and an STA clipboard.
if ($PSVersionTable.PSEdition -ne 'Desktop' -or [Threading.Thread]::CurrentThread.GetApartmentState() -ne 'STA') {
    & "$env:WINDIR\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -STA -File $PSCommandPath -Exe $Exe
    if ($LASTEXITCODE -ne 0) { throw "Windows smoke test failed ($LASTEXITCODE)" }
    return
}

$exePath = (Get-Item -LiteralPath $Exe).FullName
if ([IO.Path]::GetFileName($exePath) -ne 'Swen.exe') { throw 'Expected Swen.exe' }
$config = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'com.swen-app.swen\config.json'
if ((Test-Path -LiteralPath $config) -or (Get-Process -Name Swen -ErrorAction SilentlyContinue)) {
    throw 'Refusing to run with an existing profile or process.'
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class SwenDesktop {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)]
    private static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);
    public static IntPtr FindVisible(string title, uint owner) {
        IntPtr window = FindWindow(null, title);
        uint pid;
        return IsWindowVisible(window) && GetWindowThreadProcessId(window, out pid) != 0 && pid == owner
            ? window : IntPtr.Zero;
    }
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")]
    public static extern int CountClipboardFormats();
    [DllImport("user32.dll")]
    public static extern uint GetClipboardSequenceNumber();
}
'@

function Assert-SwenRunning {
    $app.Refresh()
    if ($app.HasExited) { throw "Swen exited unexpectedly ($($app.ExitCode))" }
}

function Wait-SwenWindow([string]$Title, [int]$Seconds) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        Assert-SwenRunning
        $handle = [SwenDesktop]::FindVisible($Title, $app.Id)
        if ($handle -ne [IntPtr]::Zero) { return $handle }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "No visible Swen window matching '$Title' after $Seconds seconds"
}

function Wait-SwenControl($Root, $Condition) {
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do {
        Assert-SwenRunning
        $item = $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $Condition)
        if ($item) { return $item }
        Start-Sleep -Milliseconds 200
    } while ([DateTime]::UtcNow -lt $deadline)
}

function Test-SwenInteraction([IntPtr]$Settings) {
    if (-not [Environment]::UserInteractive) {
        Write-Host '::warning::SKIP Alt+Q and paste: no interactive desktop.'
        return
    }
    Add-Type -AssemblyName System.Windows.Forms
    [void][SwenDesktop]::SetForegroundWindow($Settings)
    Start-Sleep -Milliseconds 500
    if ([SwenDesktop]::GetForegroundWindow() -ne $Settings) {
        Write-Host '::warning::SKIP Alt+Q and paste: settings could not get foreground focus.'
        return
    }
    [System.Windows.Forms.SendKeys]::SendWait('%q')
    $chat = Wait-SwenWindow '随问' 12
    Write-Host 'PASS Alt+Q opened the chat window.'
    if ([SwenDesktop]::CountClipboardFormats() -ne 0) {
        Write-Host '::warning::SKIP paste: clipboard not empty.'
        return
    }
    try {
        Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($chat)
        $edit = Wait-SwenControl $root ([System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
            [System.Windows.Automation.ControlType]::Edit))
        if (-not $edit) { throw 'No accessible edit control' }
        $edit.SetFocus()
    } catch {
        Assert-SwenRunning
        Write-Host "::warning::SKIP paste: UI Automation unavailable ($($_.Exception.Message))."
        return
    }
    # No Enter, no provider setup, and no network request. Check both thumbnails.
    $ownedClipboard = 0
    try {
        foreach ($number in 1,2) {
            Start-Sleep -Milliseconds 300
            if ([SwenDesktop]::GetForegroundWindow() -ne $chat -or -not $edit.Current.HasKeyboardFocus) {
                Write-Host '::warning::SKIP paste: chat input could not retain focus.'
                return
            }
            $bitmap = [Drawing.Bitmap]::new(80, 60)
            $canvas = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $canvas.Clear(@([Drawing.Color]::SteelBlue, [Drawing.Color]::SeaGreen)[$number - 1])
                [System.Windows.Forms.Clipboard]::SetImage($bitmap)
                $ownedClipboard = [SwenDesktop]::GetClipboardSequenceNumber()
            } finally {
                $canvas.Dispose()
                $bitmap.Dispose()
            }
            [System.Windows.Forms.SendKeys]::SendWait('^v')
            $name = [System.Windows.Automation.AutomationElement]::NameProperty
            $labels = [System.Windows.Automation.Condition[]]@(
                [System.Windows.Automation.PropertyCondition]::new($name, "预览图片 $number")
                [System.Windows.Automation.PropertyCondition]::new($name, "Preview image $number")
            )
            $preview = Wait-SwenControl $root ([System.Windows.Automation.OrCondition]::new($labels))
            if (-not $preview) { throw "Ctrl+V did not produce preview $number" }
            Write-Host "PASS Ctrl+V produced preview $number."
        }
    } finally {
        if ($ownedClipboard -and [SwenDesktop]::GetClipboardSequenceNumber() -eq $ownedClipboard) {
            [System.Windows.Forms.Clipboard]::Clear()
        }
    }
}

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--force-renderer-accessibility'
$app = Start-Process -FilePath $exePath -PassThru
try {
    $settings = Wait-SwenWindow '随问设置' 45
    Start-Sleep -Seconds 3
    Assert-SwenRunning
    if (-not (Test-Path -LiteralPath $config)) { throw 'First-run configuration missing' }
    Write-Host 'PASS fresh profile and visible settings window.'
    $second = Start-Process -FilePath $exePath -PassThru
    try {
        if (!$second.WaitForExit(10000) -or $second.ExitCode -ne 0) {
            throw 'Second launch did not hand off to the tray process.'
        }
    } finally {
        if (-not $second.HasExited) { $second.Kill() }
        $second.Dispose()
    }
    Assert-SwenRunning
    Write-Host 'PASS second launch reused the tray process.'
    Test-SwenInteraction $settings
    Assert-SwenRunning
} finally {
    if (-not $app.HasExited) { $app.Kill() }
    $app.Dispose()
}
