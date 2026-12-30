# LoudKey GUI: a small always-there window around bin\loudkey.exe talk mode.
# Dark, quiet styling: one accent colour (green = it is hearing you), a state line with a dot,
# 10 hotkeys, live transcript box, close to tray (right-click the tray icon for the menu).
# Windows PowerShell 5.1 or newer.
param(
    [string]$Key = 'rctrl',
    [switch]$NoStart            # open the window but do not start listening yet
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

# this is a window, not a console app: detach from whatever console started it, so the
# window does not die when that console closes, and report errors instead of vanishing.
Add-Type -TypeDefinition @'
using System;
using System.Collections.Concurrent;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

public static class LoudWin {
  [DllImport("kernel32.dll")]
  public static extern bool FreeConsole();
}

// reads a stream on a background thread and hands lines to the UI; no PowerShell code runs
// on that thread, which is what makes it safe (PS event handlers off the UI thread crash 5.1)
public class LoudReader {
  private readonly ConcurrentQueue<string> q = new ConcurrentQueue<string>();
  private int done = 0;
  public int Count { get { return q.Count; } }
  public bool Done { get { return Volatile.Read(ref done) == 1; } }
  public bool Next(out string s) { return q.TryDequeue(out s); }
  public void Start(StreamReader r, string prefix) {
    Thread t = new Thread(delegate() {
      try {
        string s;
        while ((s = r.ReadLine()) != null) { q.Enqueue(prefix + s); }
      } catch { }
      Volatile.Write(ref done, 1);
    });
    t.IsBackground = true;
    t.Start();
  }
}
'@
[void][LoudWin]::FreeConsole()
$logFile = Join-Path $env:TEMP 'loudkey-gui.log'
function Write-Log([string]$m) {
    try { Add-Content -Path $logFile -Value ((Get-Date -Format 's') + '  ' + $m) -ErrorAction SilentlyContinue } catch { }
}
# keep the window alive on hiccups in UI event handlers, and write what happened to the log
[System.Windows.Forms.Application]::SetUnhandledExceptionMode([System.Windows.Forms.UnhandledExceptionMode]::CatchException)
[System.Windows.Forms.Application]::Add_ThreadException({
        param($s, $e)
        Write-Log ('thread: ' + $e.Exception)
    })

# one instance only: two listeners would fight over the microphone
$mutex = New-Object System.Threading.Mutex($false, 'Local\LoudKeyGui')
$mine = $false
try { $mine = $mutex.WaitOne(0, $false) }
catch [System.Threading.AbandonedMutexException] { $mine = $true; Write-Log 'took over a mutex left by a dead instance' }
if (-not $mine) {
    Write-Log 'another instance already running, this one exits'
    [void][System.Windows.Forms.MessageBox]::Show('LoudKey is already running - look in the tray.', 'LoudKey')
    exit 0
}
Write-Log 'start'

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$exe = Join-Path $root 'bin\loudkey.exe'
$assets = Join-Path $root 'assets'

# ---------- icons ----------
function New-IconFromFile([string]$path, [int]$px) {
    if (-not (Test-Path $path)) { return $null }
    $img = [System.Drawing.Image]::FromFile($path)
    $bmp = New-Object System.Drawing.Bitmap($img, [System.Drawing.Size]::new($px, $px))
    $img.Dispose()
    return [System.Drawing.Icon]::FromHandle($bmp.GetHicon())
}
$appIco = $null
if (Test-Path (Join-Path $assets 'loudkey.ico')) { $appIco = New-Object System.Drawing.Icon((Join-Path $assets 'loudkey.ico')) }
else { $appIco = New-IconFromFile (Join-Path $assets 'icon-live.png') 32 }
$icoLive = New-IconFromFile (Join-Path $assets 'icon-live-32.png') 32
$icoIdle = New-IconFromFile (Join-Path $assets 'icon-idle-32.png') 32

# ---------- palette: greys, plus one accent ----------
$cBack = [System.Drawing.ColorTranslator]::FromHtml('#101014')
$cField = [System.Drawing.ColorTranslator]::FromHtml('#17171C')
$cText = [System.Drawing.ColorTranslator]::FromHtml('#D4D4D8')
$cDim = [System.Drawing.ColorTranslator]::FromHtml('#8A8A93')
$cAccent = [System.Drawing.ColorTranslator]::FromHtml('#4ADE80')     # listening
$cIdle = [System.Drawing.ColorTranslator]::FromHtml('#5A5A63')       # armed, quiet
$cBad = [System.Drawing.ColorTranslator]::FromHtml('#C0504D')        # error only
$cLine = [System.Drawing.ColorTranslator]::FromHtml('#2A2A31')

# ---------- state shared with the child process ----------
$script:outR = $null
$script:errR = $null
$script:child = $null
$script:state = 'off'          # off | idle | listening | thinking | error
$script:liveText = ''
$log = New-Object System.Text.StringBuilder
$script:quitting = $false
$script:warnedClose = $false

# ---------- window ----------
$form = New-Object System.Windows.Forms.Form
$form.Text = 'LoudKey'
$form.Size = New-Object System.Drawing.Size(600, 430)
$form.MinimumSize = $form.Size
$form.StartPosition = 'CenterScreen'
$form.BackColor = $cBack
$form.ForeColor = $cText
$form.Font = New-Object System.Drawing.Font('Segoe UI', 9)
$form.ShowIcon = $true
if ($appIco) { $form.Icon = $appIco }

$dot = New-Object System.Windows.Forms.Panel
$dot.SetBounds(16, 18, 11, 11)
$dot.BackColor = $cIdle
$form.Controls.Add($dot)

$status = New-Object System.Windows.Forms.Label
$status.SetBounds(36, 14, 540, 22)
$status.TextAlign = 'MiddleLeft'
$status.ForeColor = $cText
$status.Text = 'Not listening'
$form.Controls.Add($status)

$lblKey = New-Object System.Windows.Forms.Label
$lblKey.SetBounds(16, 50, 58, 22)
$lblKey.ForeColor = $cDim
$lblKey.Text = 'Hotkey'
$form.Controls.Add($lblKey)

$keys = [ordered]@{
    'Right Ctrl'  = 'rctrl'
    'Left Ctrl'   = 'lctrl'
    'Right Alt'   = 'ralt'
    'Left Alt'    = 'lalt'
    'Right Win'   = 'rwin'
    'Left Win'    = 'lwin'
    'Apps / Menu' = 'apps'
    'Caps Lock'   = 'caps'
    'Scroll Lock' = 'scroll'
    'Insert'      = 'insert'
}
function New-Combo([int]$x, [int]$y, [int]$w) {
    $c = New-Object System.Windows.Forms.ComboBox
    $c.SetBounds($x, $y, $w, 24)
    $c.DropDownStyle = 'DropDownList'
    $c.BackColor = $cField
    $c.ForeColor = $cText
    return $c
}
$cbKey = New-Combo 78 48 130
foreach ($k in $keys.Keys) { [void]$cbKey.Items.Add($k) }
$cbKey.SelectedItem = ($keys.Keys | Where-Object { $keys[$_] -eq $Key } | Select-Object -First 1)
if (-not $cbKey.SelectedItem) { $cbKey.SelectedIndex = 0 }
$form.Controls.Add($cbKey)

function New-Check([int]$x, [int]$y, [int]$w, [string]$text) {
    $c = New-Object System.Windows.Forms.CheckBox
    $c.SetBounds($x, $y, $w, 22)
    $c.Text = $text
    $c.ForeColor = $cText
    $c.FlatStyle = 'Standard'
    return $c
}
$cbEnter = New-Check 226 50 120 'Enter after'
$form.Controls.Add($cbEnter)
$cbClip = New-Check 356 50 150 'Copy to clipboard'
$cbClip.Checked = $true
$form.Controls.Add($cbClip)

$cbPaste = New-Check 16 80 140 'Paste instead'
$form.Controls.Add($cbPaste)
$cbBeep = New-Check 166 80 110 'Cue beeps'
$form.Controls.Add($cbBeep)

$lblQ = New-Object System.Windows.Forms.Label
$lblQ.SetBounds(290, 82, 46, 22)
$lblQ.ForeColor = $cDim
$lblQ.Text = 'Speed'
$form.Controls.Add($lblQ)
$cbBeam = New-Combo 340 80 150
[void]$cbBeam.Items.Add('accurate')
[void]$cbBeam.Items.Add('fast')
$cbBeam.SelectedIndex = 0
$form.Controls.Add($cbBeam)

function New-Button([int]$x, [int]$y, [int]$w, [string]$text) {
    $b = New-Object System.Windows.Forms.Button
    $b.SetBounds($x, $y, $w, 28)
    $b.Text = $text
    $b.BackColor = $cField
    $b.ForeColor = $cText
    $b.FlatStyle = 'Flat'
    $b.FlatAppearance.BorderColor = $cLine
    $b.TabStop = $false
    return $b
}
$btnStart = New-Button 16 116 128 'Start listening'
$form.Controls.Add($btnStart)
$btnQuit = New-Button 152 116 72 'Quit'
$form.Controls.Add($btnQuit)

$lblHint = New-Object System.Windows.Forms.Label
$lblHint.SetBounds(240, 116, 344, 34)
$lblHint.ForeColor = $cDim
$lblHint.Text = 'Closing this window hides it to the tray; right-click the tray icon for Quit.'
$form.Controls.Add($lblHint)

$txt = New-Object System.Windows.Forms.TextBox
$txt.SetBounds(16, 158, 560, 218)
$txt.Multiline = $true
$txt.ReadOnly = $true
$txt.ScrollBars = 'Vertical'
$txt.BackColor = $cField
$txt.ForeColor = $cText
$txt.Font = New-Object System.Drawing.Font('Consolas', 9.5)
$txt.BorderStyle = 'FixedSingle'
$txt.HideSelection = $false
$txt.Text = ''
$form.Controls.Add($txt)

# ---------- tray ----------
$tray = New-Object System.Windows.Forms.NotifyIcon
if ($icoIdle) { $tray.Icon = $icoIdle } elseif ($appIco) { $tray.Icon = $appIco }
$tray.Visible = $true
$tray.Text = 'LoudKey'
$menu = New-Object System.Windows.Forms.ContextMenuStrip
$miOpen = $menu.Items.Add('Open LoudKey')
$miToggle = $menu.Items.Add('Start listening')
[void]$menu.Items.Add('-')
$miQuit = $menu.Items.Add('Quit')
$tray.ContextMenuStrip = $menu

# ---------- behaviour ----------
function Set-State([string]$s) {
    $script:state = $s
    switch ($s) {
        'listening' { $status.Text = 'Listening - speak, release the key when you are done'; $dot.BackColor = $cAccent; if ($icoLive) { $tray.Icon = $icoLive } }
        'thinking' { $status.Text = 'Writing it down'; $dot.BackColor = $cAccent; if ($icoLive) { $tray.Icon = $icoLive } }
        'idle' { $status.Text = ('Ready - hold ' + $cbKey.SelectedItem + ' and talk'); $dot.BackColor = $cIdle; if ($icoIdle) { $tray.Icon = $icoIdle } }
        'off' { $status.Text = 'Not listening'; $dot.BackColor = $cIdle; if ($icoIdle) { $tray.Icon = $icoIdle } }
        'error' { $dot.BackColor = $cBad }
    }
}

function Show-Box {
    $txt.Text = $log.ToString()
    if ($script:liveText) { $txt.AppendText($script:liveText) }
    $txt.SelectionStart = $txt.TextLength
    $txt.ScrollToCaret()
}

function Add-Line([string]$s) {
    [void]$log.AppendLine((('{0:HH:mm:ss}  ' -f (Get-Date)) + $s))
    Show-Box
}

function Stop-Child {
    if ($script:child -and -not $script:child.HasExited) {
        try { $script:child.Kill(); $script:child.WaitForExit(2000) | Out-Null } catch { }
    }
    $script:child = $null
}

function Start-Child {
    Stop-Child
    if (-not (Test-Path $exe)) {
        Set-State 'error'
        $status.Text = 'bin\loudkey.exe is missing - run build.cmd first'
        return
    }
    $vk = $keys[[string]$cbKey.SelectedItem]
    $a = @('talk', '--status', '--quiet', '--key', $vk)
    if ($cbPaste.Checked) { $a += '--paste' }
    if (-not $cbClip.Checked) { $a += '--no-clip' }
    if ($cbEnter.Checked) { $a += '--enter' }
    if ($cbBeep.Checked) { $a += '--beep' }
    $a += @('--beam', $(if ($cbBeam.SelectedIndex -eq 1) { '1' } else { '4' }))
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = ($a -join ' ')
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $script:child = [System.Diagnostics.Process]::Start($psi)
    $script:outR = New-Object LoudReader
    $script:errR = New-Object LoudReader
    $script:outR.Start($script:child.StandardOutput, '')
    $script:errR.Start($script:child.StandardError, '@ ')
    Set-State 'idle'
    $btnStart.Text = 'Stop listening'
    $miToggle.Text = 'Stop listening'
    Add-Line (('listening: hotkey ' + $vk + ', ' + $(if ($cbPaste.Checked) { 'paste' } else { 'typing' }) + ', ' + $(if ($cbBeam.SelectedIndex -eq 1) { 'fast' } else { 'accurate' })))
}

$btnStart.Add_Click({
    if ($script:child -and -not $script:child.HasExited) {
        Stop-Child
        Set-State 'off'
        $btnStart.Text = 'Start listening'
        $miToggle.Text = 'Start listening'
        Add-Line 'stopped'
    } else {
        Start-Child
    }
})

function Do-Quit {
    $script:quitting = $true
    Stop-Child
    $tray.Visible = $false
    $tray.Dispose()
    $form.Close()
}
$btnQuit.Add_Click({ Do-Quit })

$miOpen.Add_Click({ $form.Show(); $form.Activate() })
$miToggle.Add_Click({ $btnStart.PerformClick() })
$miQuit.Add_Click({ Do-Quit })
$tray.Add_MouseDoubleClick({ $form.Show(); $form.Activate() })

$cbKey.Add_SelectedIndexChanged({ if ($script:child -and -not $script:child.HasExited) { Start-Child } })
$cbBeam.Add_SelectedIndexChanged({ if ($script:child -and -not $script:child.HasExited) { Start-Child } })
$cbEnter.Add_Click({ if ($script:child -and -not $script:child.HasExited) { Start-Child } })
$cbBeep.Add_Click({ if ($script:child -and -not $script:child.HasExited) { Start-Child } })
$cbPaste.Add_Click({
    if ($cbPaste.Checked) { $cbClip.Checked = $false }
    if ($script:child -and -not $script:child.HasExited) { Start-Child }
})
$cbClip.Add_Click({
    if ($cbClip.Checked) { $cbPaste.Checked = $false }
    if ($script:child -and -not $script:child.HasExited) { Start-Child }
})

$form.Add_FormClosing({
        param($s, $e)
        if ($script:quitting) { return }
        $e.Cancel = $true
        $form.Hide()
        $tray.Visible = $true
        if (-not $script:warnedClose) {
            $script:warnedClose = $true
            $tray.ShowBalloonTip(2500, 'LoudKey is still running', 'Right-click the tray icon to quit, double-click to open.', 'Info')
        }
    })

# UI thread drain of the lines the recogniser emits
function Process-Line([string]$line) {
    if ($null -eq $line) { return }
    if ($line -eq '#state listening') { $script:liveText = ''; Set-State 'listening' }
    elseif ($line -eq '#state thinking') { Set-State 'thinking' }
    elseif ($line -eq '#state idle') { $script:liveText = ''; Set-State 'idle'; Show-Box }
    elseif ($line -eq '#ready') { Add-Line 'recogniser ready' }
    elseif ($line.StartsWith('#partial ')) { $script:liveText = '> ' + $line.Substring(9); Show-Box }
    elseif ($line.StartsWith('#text ')) { $script:liveText = ''; Add-Line $line.Substring(6) }
    elseif ($line.StartsWith('@ ')) {
        $m = $line.Substring(2)
        if ($m -notmatch '^mic: ') { Add-Line $m }
    }
    elseif ($line) { Add-Line $line }
}

$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 90
$timer.Add_Tick({
        $line = ''
        if ($script:outR) {
            while ($script:outR.Next([ref]$line)) { Process-Line $line }
        }
        if ($script:errR) {
            while ($script:errR.Next([ref]$line)) { Process-Line $line }
        }
        if ($script:child -and $script:outR -and $script:outR.Done) {
            Add-Line 'listener stopped'
            $script:child = $null
            Set-State 'off'
            $btnStart.Text = 'Start listening'
            $miToggle.Text = 'Start listening'
        }
    })
$timer.Start()

if ($NoStart) { Set-State 'off' } else { Start-Child }
[void]$form.Show()
$form.Activate()
try {
    [System.Windows.Forms.Application]::Run($form)
} catch {
    Write-Log ('run loop: ' + $_)
    [void][System.Windows.Forms.MessageBox]::Show(('LoudKey hit a problem and closed.`r`n`r`n' + $_), 'LoudKey', 'OK', 'Error')
}
$timer.Stop()
Stop-Child
[void]$mutex.ReleaseMutex()
[void]$mutex.Dispose()
Write-Log 'exit'
