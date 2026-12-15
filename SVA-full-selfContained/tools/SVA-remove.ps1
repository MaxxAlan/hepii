# SPDX-License-Identifier: MPL-2.0
# SVA-remove-old.ps1 - remove SVA from a machine completely, whatever the uninstaller does.
#
# Why: on 0.6.1 (and 0.6.3) the uninstaller runs `rseb-reset --recover-service` with Return="check". When the DACL of
# C:\ProgramData\rseb-recovery-v1 was changed by an earlier install, that action fails, MSI answers 1722/1603, and the
# product stays. This script tries the proper uninstall first (after repairing that DACL), then removes every trace by
# hand: service, scheduled task, install tree, ProgramData, AppData state, ARP entry, MSI registration, registry keys,
# shortcuts and the lab certificate. Everything it deletes is recorded, and the registry keys and logs are backed up
# to C:\Users\Public\SVA-remove-backup-<stamp> before it touches them.
#
# Usage:
#   SVA-remove.cmd                          (double-click)  remove everything, 10-second countdown
#   pwsh -File SVA-remove.ps1 -Diagnose      show what would go, change nothing
#
# Where it needs a human: the countdown (Enter starts at once instead of waiting 10 s) and the very end (Enter
# closes the window). Everything between runs on its own; the two long steps print how long they may take so a
# silent window is not mistaken for a hang.
#
# Nothing is installed afterwards. Install the new build when you are ready.
[CmdletBinding()]
param(
    [switch]$Diagnose,
    [switch]$NoCountdown,
    [switch]$ForceRecovery,
    [int]$RecoveryWaitSeconds = 300,
    [int]$MsiTimeoutSeconds = 600
)

# 0.7.8 (4a): never hold the install tree (or its tools folder) open while removing it. The shortcut that starts this
# script now runs from the system directory; the script itself moves there before it touches anything.
Set-Location $env:SystemRoot

$ErrorActionPreference = 'Continue'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
# 0.7.7 final (W285, measured 2026-12-12 by audit): the report stays in Public so the person can find it, but **no secret
# goes there**. The backup used to copy `rseb-recovery-v1` - whose `config-key\c1.bin`/`c2.bin` are a machine-scoped DPAPI
# blob that any user of this machine could decrypt - and the `HKLM\SOFTWARE\SVA\Report` endpoint into
# `C:\Users\Public\SVA-remove-backup-*`. It is logs only now, in a folder only SYSTEM and Administrators can read.
$reportPath = "C:\Users\Public\SVA-remove-report-$stamp.txt"
$backupDir = Join-Path $env:ProgramData "SVA-remove\backup-$stamp"
$script:lines = @()
$script:removed = @()
$script:failed = @()

function Say([string]$text, [string]$colour = 'Gray') {
    Write-Host $text -ForegroundColor $colour
    $script:lines += $text
}
function Head([string]$text) { Say ''; Say "== $text" 'Cyan' }
function Save-Report {
    try { [IO.File]::WriteAllLines($reportPath, $script:lines, (New-Object Text.UTF8Encoding($false))) } catch { }
}
function Try-Step([string]$what, [scriptblock]$action) {
    try { & $action; $script:removed += $what; Say "  removed: $what" 'Green' }
    catch { $script:failed += "$what :: $($_.Exception.Message)"; Say "  FAILED : $what :: $($_.Exception.Message)" 'Red' }
}

# An MSI package code is not the product code, so convert: reverse the text of the first three groups, then swap each
# byte pair of the last two. Measured 2026-11-22 against a real machine registry:
#   {3501A1EA-342A-43D6-B42D-8DC9B2128541} <=> AE1A1053A2436D344BD2D89C2B215814
function ConvertTo-PackedGuid([string]$guid) {
    $g = $guid.Trim('{', '}').Replace('-', '')
    if ($g.Length -ne 32) { return $null }
    $one = -join $g.Substring(0, 8).ToCharArray()[7..0]
    $two = -join $g.Substring(8, 4).ToCharArray()[3..0]
    $three = -join $g.Substring(12, 4).ToCharArray()[3..0]
    $rest = $g.Substring(16)
    $pairs = ''
    for ($i = 0; $i -lt $rest.Length; $i += 2) { $pairs += $rest.Substring($i + 1, 1) + $rest.Substring($i, 1) }
    return ($one + $two + $three + $pairs).ToUpper()
}

# ---------------------------------------------------------------- bitness, then elevation
# The same arguments, for the two restarts below.
function Get-SelfArguments {
    $list = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    foreach ($pair in $PSBoundParameters.GetEnumerator()) {
        if ($pair.Value -is [switch]) { if ($pair.Value.IsPresent) { $list += "-$($pair.Key)" } }
        else { $list += @("-$($pair.Key)", "`"$($pair.Value)`"") }
    }
    return $list
}

# A 32-bit PowerShell cannot see the 64-bit registry view or the machine certificate stores, so it reads the machine
# as "SVA is not installed", skips msiexec /x, then cannot delete the certificate (`Cannot find a provider with the
# name 'Cert'`). Measured 2026-11-24 11:50: the shortcut started SysWOW64 powershell.exe and the run ended NOT FULLY
# CLEAN with the ARP entry, its MSI registration and one certificate still there. Restart in the 64-bit host instead;
# Sysnative is how a 32-bit process reaches the real System32 (System32 would be redirected to SysWOW64).
if (-not [Environment]::Is64BitProcess -and [Environment]::Is64BitOperatingSystem) {
    $ps64 = Join-Path $env:SystemRoot 'Sysnative\WindowsPowerShell\v1.0\powershell.exe'
    if (Test-Path $ps64) {
        Say 'This is a 32-bit shell, which cannot see the 64-bit registry or the machine certificate stores.' 'Yellow'
        Say 'Restarting in 64-bit PowerShell...' 'Yellow'
        try { $proc = Start-Process $ps64 -WorkingDirectory $env:SystemRoot -ArgumentList (Get-SelfArguments) -Wait -PassThru; exit $proc.ExitCode }
        catch { Say "Could not restart in 64-bit PowerShell: $($_.Exception.Message)" 'Red'; Save-Report; exit 1 }
    }
    Say 'This is a 32-bit shell and no 64-bit PowerShell exists; the result below may be wrong.' 'Red'
}

$id = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($id)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) -and -not $Diagnose) {
    Say 'Asking Windows for administrator rights...' 'Yellow'
    Say 'A second window opens with administrator rights and does the work.' 'Yellow'
    Say 'Leave both windows open; this one waits and closes by itself when that one finishes.' 'Yellow'
    try {
        $hostExe = (Get-Process -Id $PID).Path
        $proc = Start-Process $hostExe -WorkingDirectory $env:SystemRoot -ArgumentList (Get-SelfArguments) -Verb RunAs -Wait -PassThru
        exit $proc.ExitCode
    } catch {
        Say 'Elevation was refused; nothing was changed.' 'Red'
        Save-Report; exit 1
    }
}

Say "SVA removal - $([DateTime]::Now.ToString('yyyy-MM-dd HH:mm:ss'))"
Say "machine : $env:COMPUTERNAME   user : $($id.Name)"

$arpRoots = @(
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
)
$products = @()
foreach ($root in $arpRoots) {
    if (-not (Test-Path $root)) { continue }
    $products += Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        if ($p -and ($p.DisplayName -match 'SVA|rseb' -or $p.Publisher -match 'rseb')) {
            [pscustomobject]@{ Key = $_.PSChildName; Root = $root; Name = $p.DisplayName; Version = $p.DisplayVersion }
        }
    }
}

Head 'What is on this machine'
if (-not $products) { Say '  no SVA entry in Programs and Features' }
foreach ($p in $products) { Say ("  {0}  {1}  {2}" -f $p.Name, $p.Version, $p.Key) }
$services = @(Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'rseb|sva' -or $_.DisplayName -match 'SVA|rseb' })
foreach ($s in $services) { Say ("  service: {0} ({1}) {2}" -f $s.Name, $s.Status, $s.DisplayName) }
$tree = 'C:\Program Files\SVA'
Say ("  tree   : {0} exists = {1}" -f $tree, (Test-Path $tree))
$dataDirs = @("$env:ProgramData\rseb", "$env:ProgramData\rseb-recovery-v1", "$env:ProgramData\SVA") | Where-Object { Test-Path $_ }
foreach ($d in $dataDirs) { Say "  data   : $d" }
$stateDirs = @("$env:LOCALAPPDATA\SVA") | Where-Object { Test-Path $_ }
foreach ($d in $stateDirs) { Say "  state  : $d" }
$certs = @(Get-ChildItem Cert:\LocalMachine\Root, Cert:\LocalMachine\TrustedPublisher -ErrorAction SilentlyContinue |
    Where-Object { $_.Subject -match 'SVA signing|rseb' })
foreach ($c in $certs) { Say ("  cert   : {0}  {1}" -f $c.Subject, $c.Thumbprint) }
$tasks = @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match 'rseb|sva' })
foreach ($t in $tasks) { Say ("  task   : {0}" -f $t.TaskName) }

if ($Diagnose) {
    Say ''
    Say "Diagnose only: nothing was changed. Report: $reportPath" 'Green'
    Save-Report
    exit 0
}

# 0.7.8 (W311): go dung loai tru Windows Defender ma ban cai da them, chi cho C:\Program Files\SVA. Bo lai mot loai tru
# tro thanh mot lo hong tren may khong con SVA.
$svaDir = 'C:\Program Files\SVA'
$removed = $false
try { Remove-MpPreference -ExclusionPath $svaDir -ErrorAction Stop; $removed = $true } catch { }
try {
    $key = 'HKLM:\SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths'
    if (Test-Path $key) {
        Remove-ItemProperty -Path $key -Name $svaDir -ErrorAction SilentlyContinue
        $removed = -not (Test-Path $key) -or ($null -eq (Get-ItemProperty -Path $key -ErrorAction SilentlyContinue).$svaDir)
    }
} catch { }
if ($removed) { Say ("  defender: da go loai tru cho {0}." -f $svaDir) 'Green' }
else { Say ("  defender: khong go duoc loai tru cho {0} (Tamper Protection?). Hay tu go trong Windows Security." -f $svaDir) 'Yellow' }

Say ''
Say 'This removes SVA from this machine: service, scheduled task, install tree, ProgramData,' 'Yellow'
Say 'AppData state, Programs and Features entry, MSI registration, registry keys, shortcuts' 'Yellow'
Say 'and the SVA lab certificate.' 'Yellow'
Say "Backup of logs (no keys, no secrets) goes to: $backupDir" 'Yellow'
if (-not $NoCountdown) {
    Say ''
    Say 'PRESS ENTER to start now, or press Ctrl+C to cancel.' 'Yellow'
    Say 'If you press nothing it starts by itself in 10 seconds.' 'Yellow'
    $pressed = $false
    for ($i = 10; $i -ge 1; $i--) {
        Write-Host "`r  starting in $i s - press Enter to start now " -NoNewline
        try { if ([Console]::KeyAvailable) { [Console]::ReadKey($true) | Out-Null; $pressed = $true; break } } catch { }
        Start-Sleep -Seconds 1
    }
    Write-Host "`r                                                       "
    if ($pressed) { Say 'Starting now (you pressed Enter).' 'Yellow' } else { Say 'Starting now (countdown finished).' 'Yellow' }
}

# ---------------------------------------------------------------- backup
Head 'Backup before deleting anything (logs only: no keys, no secrets)'
try {
    New-Item -ItemType Directory -Force $backupDir | Out-Null
    # SYSTEM and Administrators only (0.7.7 final, W285): the script already restarted itself elevated, and a backup that any
    # user of the machine can read is not a backup. `icacls` because this is plain Windows PowerShell.
    & icacls.exe $backupDir /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' | Out-Null
    # `HKLM\SOFTWARE\SVA\Report` is deliberately **not** exported: it carries the report endpoint and its token.
    $regKeys = @(
        'HKLM\SOFTWARE\rseb', 'HKLM\SOFTWARE\SVA\Install', 'HKLM\SOFTWARE\SVA\Policy',
        'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM\SOFTWARE\Classes\Installer\Products',
        'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Products'
    )
    foreach ($k in $regKeys) {
        $leaf = ($k -split '\\')[-1]
        if ($k -eq 'HKLM\SOFTWARE\SVA\Install') { $leaf = 'SVA-Install' }
        if ($k -eq 'HKLM\SOFTWARE\SVA\Policy') { $leaf = 'SVA-Policy' }
        & reg.exe export $k (Join-Path $backupDir "$leaf.reg") /y 2>$null | Out-Null
    }
    # Logs only (0.7.7 final, W285): no `*.bin`/`*.dat`, no `config-key\`, no report token. A file the person needs to restore
    # the machine cannot be reconstructed from this folder - the instructions in the report say where the real state is.
    $logExtensions = @('.log', '.jsonl', '.txt')
    foreach ($d in $dataDirs) {
        if (-not (Test-Path -LiteralPath $d)) { continue }
        $target = Join-Path $backupDir (Split-Path $d -Leaf)
        New-Item -ItemType Directory -Force $target | Out-Null
        Get-ChildItem -LiteralPath $d -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
            if ($logExtensions -notcontains $_.Extension.ToLowerInvariant()) { return }
            $relative = $_.FullName.Substring($d.Length).TrimStart('\')
            if ($relative -like 'config-key\*') { return }
            $dest = Join-Path $target $relative
            New-Item -ItemType Directory -Force (Split-Path $dest -Parent) | Out-Null
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Force -ErrorAction SilentlyContinue
        }
    }
    ($products | Format-List | Out-String) | Set-Content (Join-Path $backupDir 'products.txt') -Encoding utf8
    Say "  backup: $backupDir (logs only)" 'Green'
} catch { Say "  backup incomplete: $($_.Exception.Message)" 'Yellow' }

# ---------------------------------------------------------------- the proper uninstall first
function Repair-RecoveryAcl {
    $path = Join-Path $env:ProgramData 'rseb-recovery-v1'
    if (-not (Test-Path $path)) { return 'no recovery directory' }
    try {
        $acl = Get-Acl $path
        $wanted = @('NT AUTHORITY\SYSTEM', 'BUILTIN\Administrators')
        $changed = $false
        foreach ($rule in @($acl.Access)) {
            if ($rule.IdentityReference.Value -notin $wanted) { $acl.RemoveAccessRule($rule) | Out-Null; $changed = $true }
        }
        if (-not $acl.AreAccessRulesProtected) { $acl.SetAccessRuleProtection($true, $false); $changed = $true }
        foreach ($identity in $wanted) {
            $rule = New-Object System.Security.AccessControl.FileSystemAccessRule(
                $identity, 'FullControl',
                [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit',
                [System.Security.AccessControl.PropagationFlags]::None,
                [System.Security.AccessControl.AccessControlType]::Allow)
            $acl.SetAccessRule($rule)
        }
        if ($acl.Owner -ne 'NT AUTHORITY\SYSTEM') { $acl.SetOwner([Security.Principal.NTAccount]'NT AUTHORITY\SYSTEM'); $changed = $true }
        if ($changed) { Set-Acl -Path $path -AclObject $acl; return 'repaired' }
        return 'already correct'
    } catch { return "repair failed: $($_.Exception.Message)" }
}

function Invoke-Msi([string[]]$arguments, [string]$label) {
    $log = Join-Path $backupDir "msi-$label.log"
    Say ("  msiexec {0}" -f ($arguments -join ' '))
    Say ("  msiexec prints nothing while it runs; it may take up to {0} minutes. Wait for the 'exit' line - do not close this window." -f [int]($MsiTimeoutSeconds / 60)) 'Gray'
    $proc = Start-Process msiexec -ArgumentList ($arguments + @('/qn', '/l*v', "`"$log`"")) -PassThru
    $done = $proc.WaitForExit($MsiTimeoutSeconds * 1000)
    if (-not $done) {
        try { $proc.Kill() } catch { }
        Say ("  msiexec did not finish in {0}s; killed it (the 0.6.1 hang)" -f $MsiTimeoutSeconds) 'Yellow'
        return -1
    }
    $code = $proc.ExitCode
    Say ("  exit {0}" -f $code) $(if ($code -in 0, 1605, 3010, 1641) { 'Green' } else { 'Yellow' })
    if ($code -eq 1605) { Say '  1605 = Windows Installer does not know this product any more (an earlier attempt already removed it)' 'Green' }
    return $code
}

# Recovery first. The MSI's own RecoverBeforeRemoval cannot run when the product is unregistered or its installer is
# broken, and that is the machine this script exists for. The reset tool refuses a plain elevated administrator
# ("recovery identity: SYSTEM required", measured 2026-11-22), so it runs through a one-off SYSTEM task and the result
# is read from %ProgramData%\rseb\recover-service.log.
#
# Two changes after the 2026-11-24 09:54 run looked hung: the task is registered with Register-ScheduledTask instead of
# schtasks.exe (the cmd quoting broke in PowerShell, the task was never created, and the wait loop had nothing to wait
# for), and a machine with nothing pending - no S-1-5-* snapshot folder under the state directory, which is what a real
# failed session leaves - skips the SYSTEM call instead of waiting for a log that will never appear.
$script:recoveryCompleted = $false
$script:recoverySafe = $false
function Test-RestorePending {
    $state = Join-Path $env:ProgramData 'rseb-recovery-v1\state'
    if (-not (Test-Path $state)) { return $false }
    return @(Get-ChildItem $state -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'S-1-5-*' }).Count -gt 0
}

function Invoke-ServiceRecovery {
    # W293 (2026-12-12, measured): the tool has been `sva-reset.exe` since 0.7.0; this pointed at `rseb-reset.exe`, which no
    # current install carries, so the recovery step always answered "not found" and a pending restore was never run.
    $reset = 'C:\Program Files\SVA\sva-reset.exe'
    if (-not (Test-Path $reset)) {
        if (-not (Test-RestorePending)) { $script:recoverySafe = $true; return 'no sva-reset.exe and no snapshot waiting; nothing to put back' }
        return 'no sva-reset.exe but a restore IS waiting: reinstall SVA first, then run this tool again'
    }
    if (-not (Test-RestorePending) -and -not $ForceRecovery) {
        $script:recoverySafe = $true
        return 'nothing is pending (no snapshot folder under rseb-recovery-v1\state); skipped - use -ForceRecovery to run it anyway'
    }
    $log = Join-Path $env:ProgramData 'rseb\recover-service.log'
    $before = 0
    if (Test-Path $log) { $before = (Get-Item $log).Length }
    $task = 'SVA-recover-once'
    if (Get-Command Register-ScheduledTask -ErrorAction SilentlyContinue) {
        $action = New-ScheduledTaskAction -Execute $reset -Argument '--recover-service'
        $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
        $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 15)
        Register-ScheduledTask -TaskName $task -Action $action -Principal $principal -Settings $settings -Force -ErrorAction Stop | Out-Null
        Start-ScheduledTask -TaskName $task -ErrorAction Stop
    } else {
        & schtasks.exe /create /tn $task /tr "`"$reset`" --recover-service" /sc once /st 23:59 /ru SYSTEM /rl HIGHEST /f 2>&1 | Out-Null
        & schtasks.exe /run /tn $task 2>&1 | Out-Null
    }
    Say '  waiting for the SYSTEM restore (up to 5 minutes; it prints every 20 s)' 'Gray'
    $started = Get-Date
    $deadline = $started.AddSeconds($RecoveryWaitSeconds)
    $done = $false
    $last = Get-Date
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Seconds 5
        if (((Get-Date) - $last).TotalSeconds -ge 20) { $last = Get-Date; Say ("    still waiting ({0}s)" -f [int]((Get-Date) - $started).TotalSeconds) 'Gray' }
        if ((Test-Path $log) -and ((Get-Item $log).Length -gt $before)) {
            $tail = (Get-Content $log -Tail 3 -ErrorAction SilentlyContinue) -join ' '
            if ($tail -match 'recover_service=completed') { $done = $true; break }
            if ($tail -match 'incomplete') { break }
        }
    }
    Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    & schtasks.exe /delete /tn $task /f 2>&1 | Out-Null
    $script:recoveryCompleted = $done
    if ($done) { return 'recover_service=completed' }
    $tailText = 'no log'
    if (Test-Path $log) { $tailText = ((Get-Content $log -Tail 2 -ErrorAction SilentlyContinue) -join ' / ') }
    return "recovery did not report completion within $RecoveryWaitSeconds s ($tailText)"
}

Head 'Recovery first'
Say ('  recovery directory: ' + (Repair-RecoveryAcl))

# The uninstaller's own RecoverBeforeRemoval runs `rseb-reset --recover-service`, and that fails while rseb-service is
# still running: the service holds `state\service-audit.jsonl.writer`, so the reset reports `audit writer: ... being
# used by another process (os error 32)`, exits 1, and Windows Installer answers 1722 then 1603. Measured 2026-11-24
# 12:13 (exit 1603 twice) and 12:14 (same command with the service stopped: "service recovery completed", exit 0).
# Stop the service first - the uninstall would stop it anyway, only later than this action.
foreach ($s in @(Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'rseb|sva' })) {
    if ($s.Status -eq 'Stopped') { continue }
    $name = $s.Name
    Try-Step "stop service $name before uninstall" {
        Stop-Service -Name $name -Force -ErrorAction Stop
        (Get-Service $name).WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
    }
}

Say ('  ' + (Invoke-ServiceRecovery)) $(if ($script:recoveryCompleted) { 'Green' } else { 'Yellow' })

if ($products) {
    Head 'Proper uninstall'
    foreach ($p in $products) {
        if ($p.Key -notmatch '^\{[0-9A-Fa-f-]{36}\}$') { Say "  skip (not a product code): $($p.Key)" 'Yellow'; continue }
        $code = Invoke-Msi @('/x', $p.Key) "remove-$($p.Key.Trim('{','}'))"
        if ($code -notin 0, 1605, 3010, 1641) {
            Say '  retrying after repairing the recovery directory again' 'Yellow'
            Say ('  ' + (Repair-RecoveryAcl))
            $code = Invoke-Msi @('/x', $p.Key) "remove-retry-$($p.Key.Trim('{','}'))"
        }
        Say ("  after {0}: {1}" -f $p.Version, $(if ($code -in 0, 1605, 3010, 1641) { 'uninstalled' } else { 'still there, will be removed by hand' })) $(if ($code -in 0, 1605, 3010, 1641) { 'Green' } else { 'Yellow' })
    }
} else { Say ''; Say 'Nothing registered, so only leftovers are cleaned.' 'Yellow' }

# ---------------------------------------------------------------- remove every trace by hand
Head 'Remove what is left'

# The old names are for a 0.6.9 tree that a 0.7.0 machine may still carry.
# W293 (2026-12-12, measured): the CEF engine process is `sva_browser_host` (underscore) - the hyphen name below never
# matched it, so the exam window could be alive while its files were removed.
$procNames = @('sva-runtime', 'sva-agent', 'sva-browser-host', 'sva_browser_host', 'sva-launcher', 'sva-service', 'sva-reset', 'rseb-runtime', 'rseb-agent', 'rseb-browser-host', 'rseb_browser_host', 'rseb-launcher', 'rseb-service', 'rseb-reset')
foreach ($n in $procNames) {
    Get-Process $n -ErrorAction SilentlyContinue | ForEach-Object {
        Try-Step "process $n ($($_.Id))" { $_.Kill(); }
    }
}
Start-Sleep -Seconds 2

foreach ($s in @(Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'rseb|sva' -or $_.DisplayName -match 'SVA|rseb' })) {
    Try-Step "service $($s.Name)" {
        if ($s.Status -ne 'Stopped') { Stop-Service -Name $s.Name -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 500
        & sc.exe delete $s.Name | Out-Null
        if (Get-Service -Name $s.Name -ErrorAction SilentlyContinue) { throw 'service still present' }
    }
}
# A service whose binary lives in the install tree but whose name is unusual.
Get-CimInstance Win32_Service -ErrorAction SilentlyContinue |
    Where-Object { $_.PathName -match 'rseb|\\SVA\\' } | ForEach-Object {
        $svcName = $_.Name
        Try-Step "service $svcName (by image path)" {
            Stop-Service -Name $svcName -Force -ErrorAction SilentlyContinue
            & sc.exe delete $svcName | Out-Null
        }
    }

foreach ($t in @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match 'rseb|sva' })) {
    $tn = $t.TaskName; $tp = $t.TaskPath
    Try-Step "scheduled task $tp$tn" { Unregister-ScheduledTask -TaskName $tn -TaskPath $tp -Confirm:$false }
}

$folders = @('C:\Program Files\SVA', 'C:\Program Files (x86)\SVA', "$env:ProgramData\rseb", "$env:ProgramData\SVA")
# The recovery directory holds the sealed backup and the provisioned secrets: deleting it before the machine is
# restored removes the only thing that can put the machine back. Delete it only after a recovery that reported
# completed; otherwise keep it and say so.
if ($script:recoveryCompleted -or $script:recoverySafe) { $folders += "$env:ProgramData\rseb-recovery-v1" }
foreach ($dir in $folders) {
    if (Test-Path $dir) { Try-Step "folder $dir" { Remove-Item $dir -Recurse -Force } }
}
if (-not ($script:recoveryCompleted -or $script:recoverySafe) -and (Test-Path "$env:ProgramData\rseb-recovery-v1")) {
    Say '  KEPT: C:\ProgramData\rseb-recovery-v1 (recovery did not complete; it is the only way to restore this machine)' 'Yellow'
}
# Per-user state of the client.
foreach ($dir in @("$env:LOCALAPPDATA\SVA", "$env:APPDATA\SVA")) {
    if (Test-Path $dir) { Try-Step "folder $dir" { Remove-Item $dir -Recurse -Force } }
}

foreach ($lnk in @(
    "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\SVA.lnk",
    "$env:PUBLIC\Desktop\SVA.lnk",
    "$env:USERPROFILE\Desktop\SVA.lnk"
)) { if (Test-Path $lnk) { Try-Step "shortcut $lnk" { Remove-Item $lnk -Force } } }
Get-ChildItem "$env:ProgramData\Microsoft\Windows\Start Menu\Programs" -Filter 'SVA*' -ErrorAction SilentlyContinue | ForEach-Object {
    $p = $_.FullName
    Try-Step "shortcut $p" { Remove-Item $p -Recurse -Force }
}

# Both stores, by name: `$c.PSParentPath` is not a usable path element (it is
# `Microsoft.PowerShell.Security\Certificate::LocalMachine\Root`), so the old one-liner built a path that does not
# exist, failed with a non-terminating error, and the step was still recorded as removed. Measured 2026-11-24 11:54:
# the certificate stayed in Root and TrustedPublisher and the run ended NOT FULLY CLEAN with nothing to act on.
foreach ($storeName in @('Root', 'TrustedPublisher')) {
    foreach ($c in @(Get-ChildItem "Cert:\LocalMachine\$storeName" -ErrorAction SilentlyContinue |
                     Where-Object { $_.Subject -match 'SVA signing|rseb' })) {
        $thumb = $c.Thumbprint
        Try-Step "certificate $storeName $thumb" {
            Remove-Item -LiteralPath "Cert:\LocalMachine\$storeName\$thumb" -Force -ErrorAction Stop
            if (Test-Path "Cert:\LocalMachine\$storeName\$thumb") { throw 'certificate still present' }
        }
    }
}

# Programs and Features entries whose product is gone, including the ones the uninstaller left behind.
foreach ($rootName in $arpRoots) {
    $root = $rootName
    Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        if ($p -and ($p.DisplayName -match 'SVA|rseb' -or $p.Publisher -match 'rseb')) {
            $keyPath = $_.PSPath
            $label = "$($p.DisplayName) $($p.DisplayVersion)"
            Try-Step "ARP entry $label" { Remove-Item -Path $keyPath -Recurse -Force }
        }
    }
}

# MSI keeps its own registration per product. Remove it for every product code we saw, plus the upgrade code, so a
# later install does not think an old version is still present.
$packed = @()
foreach ($p in $products) { if ($p.Key -match '^\{[0-9A-Fa-f-]{36}\}$') { $packed += ConvertTo-PackedGuid $p.Key } }
$packed += ConvertTo-PackedGuid '{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}'
$packed += ConvertTo-PackedGuid '{E4D3C2B1-06F5-8174-A9B2-C3D4E5F60718}'
$packed = $packed | Where-Object { $_ } | Sort-Object -Unique
foreach ($pk in $packed) {
    foreach ($base in @(
        'HKLM:\SOFTWARE\Classes\Installer\Products',
        'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Products'
    )) {
        $path = Join-Path $base $pk
        if (Test-Path $path) { Try-Step "MSI registration $pk" { Remove-Item $path -Recurse -Force } }
    }
}
$upgradePacked = ConvertTo-PackedGuid '{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}'
foreach ($base in @(
    'HKLM:\SOFTWARE\Classes\Installer\UpgradeCodes',
    'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UpgradeCodes'
)) {
    $path = Join-Path $base $upgradePacked
    if (Test-Path $path) { Try-Step "UpgradeCodes $upgradePacked" { Remove-Item $path -Recurse -Force } }
}

foreach ($key in @('HKLM:\SOFTWARE\rseb', 'HKLM:\SOFTWARE\SVA', 'HKLM:\SOFTWARE\WOW6432Node\rseb')) {
    if (Test-Path $key) { Try-Step "registry $key" { Remove-Item $key -Recurse -Force } }
}

# ---------------------------------------------------------------- what is left
Head 'What is left now'
$leftArp = @()
foreach ($root in $arpRoots) {
    if (-not (Test-Path $root)) { continue }
    $leftArp += Get-ChildItem $root -ErrorAction SilentlyContinue | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
        if ($p -and ($p.DisplayName -match 'SVA|rseb' -or $p.Publisher -match 'rseb')) { $p.DisplayName + ' ' + $p.DisplayVersion }
    }
}
Say ("  Programs and Features entries : {0}" -f @($leftArp).Count)
$leftSvc = @(Get-Service -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'rseb|sva' -or $_.DisplayName -match 'SVA|rseb' })
Say ("  services                       : {0}" -f $leftSvc.Count)
Say ("  C:\Program Files\SVA           : {0}" -f (Test-Path 'C:\Program Files\SVA'))
Say ("  ProgramData\rseb(-recovery-v1) : {0}" -f ((Test-Path "$env:ProgramData\rseb") -or (Test-Path "$env:ProgramData\rseb-recovery-v1")))
Say ("  HKLM\SOFTWARE\rseb             : {0}" -f (Test-Path 'HKLM:\SOFTWARE\rseb'))
$leftCert = @(foreach ($storeName in @('Root', 'TrustedPublisher')) {
    Get-ChildItem "Cert:\LocalMachine\$storeName" -ErrorAction SilentlyContinue | Where-Object { $_.Subject -match 'SVA signing|rseb' }
})
Say ("  SVA certificates (Root+TrustedPublisher) : {0}" -f $leftCert.Count)
$leftTask = @(Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object { $_.TaskName -match 'rseb|sva' })
Say ("  scheduled tasks                : {0}" -f $leftTask.Count)

$clean = (@($leftArp).Count -eq 0) -and ($leftSvc.Count -eq 0) -and (-not (Test-Path 'C:\Program Files\SVA')) -and
         (-not (Test-Path "$env:ProgramData\rseb")) -and (-not (Test-Path "$env:ProgramData\rseb-recovery-v1")) -and
         (-not (Test-Path 'HKLM:\SOFTWARE\rseb')) -and ($leftCert.Count -eq 0) -and ($leftTask.Count -eq 0)

Say ''
if ($clean) {
    Say 'CLEAN - SVA is gone from this machine. Nothing was installed.' 'Green'
    Say 'Install the new build when you are ready.' 'Green'
} else {
    Say 'NOT FULLY CLEAN - send this report and the backup folder name to your administrator:' 'Red'
    Say "  $reportPath" 'Red'
    if (-not ($script:recoveryCompleted -or $script:recoverySafe)) {
        Say '  note: C:\ProgramData\rseb-recovery-v1 was kept on purpose - recovery did not report completed,' 'Red'
        Say '        so that folder is the only way to put this machine back. Run the tool again once the' 'Red'
        Say '        restore succeeds, or ask your administrator to run sva-reset --recover-service as SYSTEM.' 'Red'
    }
    if ($script:failed) { Say '  failed steps:' 'Red'; $script:failed | ForEach-Object { Say "    $_" 'Red' } }
}
Say ''
Say ("removed steps: {0}   failed steps: {1}" -f $script:removed.Count, $script:failed.Count)
Say "backup       : $backupDir"
Say "report       : $reportPath"
Save-Report
# Started by SVA-remove.cmd: that wrapper prints its own last line and pauses, so this would ask twice.
if ($env:SVA_REMOVE_WRAPPER -ne '1') {
    Say ''
    Say 'PRESS ENTER to close this window.' 'Yellow'
    try { Read-Host | Out-Null } catch { }
}
if ($clean) { exit 0 } else { exit 10 }
