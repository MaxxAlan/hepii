# SPDX-License-Identifier: MPL-2.0
# Remove installs of older SVA packages *before* Windows Installer looks for an upgrade (0.6.5-fix, owner decision
# 2026-11-22).
#
# Why: an installed 0.6.1-style product cannot uninstall itself. Its removal step (`RecoverBeforeRemoval`,
# `rseb-reset --recover-service`, Return="check") fails when `C:\ProgramData\rseb-recovery-v1` carries an ACL the
# service did not create, Windows Installer reports 1722, and — because `RemoveExistingProducts` runs inside the new
# package's transaction — the *new* install fails with it. Removing the old registration first means the old product is
# never asked to remove itself.
#
# Generic on purpose: the products are enumerated through the UpgradeCodes key, never by version.
# Every step is best effort and logged; a cleanup failure must not fail the install (the custom action is
# Return="ignore").
param(
    [string]$ProductCode = '',
    [string]$UpgradeCode = '{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}',
    [string]$LabCertThumbprint = '9B7B81E50AE1A1AA95B5874CEE9C2C8ED8FEDE62',
    [string]$InstallFolder = '',
    [string]$LogPath = '',
    # `records` (what the MSI runs, after InstallFiles): delete only the old product's Windows Installer records, so
    # Add/Remove Programs keeps one entry. The service, the recovery task and the install tree belong to the new
    # install by then and are left alone. `full` (manual/lab) also stops the service, removes the task, deletes the
    # tree when no other product names it, and untrusts the lab certificate.
    [ValidateSet('records', 'full')][string]$Mode = 'records',
    # Report what would be removed and change nothing (lab/qualification).
    [switch]$DryRun
)

$ErrorActionPreference = 'SilentlyContinue'

if (-not $LogPath) { $LogPath = Join-Path $env:ProgramData 'SVA\install-log\legacy-cleanup.log' }
New-Item -ItemType Directory -Force -Path (Split-Path $LogPath) | Out-Null

function Write-Log([string]$Message) {
    "[{0}] {1}" -f (Get-Date -Format 'yyyy-MM-ddTHH:mm:ssZ'), $Message |
        Add-Content -Path $LogPath -Encoding utf8
}

# The packed form Windows Installer stores UpgradeCodes and Products under. Measured on a real install: the first
# three groups have their hex text reversed, the fourth group has each *byte* (two hex characters) reversed, and the
# last 12 hex characters are kept — {3501A1EA-342A-43D6-B42D-8DC9B2128541} is stored as
# AE1A1053A2436D344BD2D89C2B215814, and E4D3C2B106F58174A9B2C3D4E5F60718 unpacks to
# {1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}.
function Reverse-Text([string]$s) { $c = $s.ToCharArray(); [array]::Reverse($c); -join $c }
# Swap the two hex characters of every byte; self-inverse, so pack and unpack use it the same way.
function Swap-Nibbles([string]$s) {
    -join (0..([int]($s.Length / 2) - 1) | ForEach-Object { $s.Substring($_ * 2 + 1, 1) + $s.Substring($_ * 2, 1) })
}

function ConvertTo-PackedGuid([string]$Guid) {
    $hex = $Guid.Trim('{', '}').Replace('-', '')
    if ($hex.Length -ne 32) { return $null }
    ((Reverse-Text $hex.Substring(0, 8)) + (Reverse-Text $hex.Substring(8, 4)) + (Reverse-Text $hex.Substring(12, 4)) +
        (Swap-Nibbles $hex.Substring(16, 4)) + (Swap-Nibbles $hex.Substring(20))).ToUpperInvariant()
}

function ConvertFrom-PackedGuid([string]$Packed) {
    if ($Packed.Length -ne 32) { return $null }
    $a = Reverse-Text $Packed.Substring(0, 8)
    $b = Reverse-Text $Packed.Substring(8, 4)
    $c = Reverse-Text $Packed.Substring(12, 4)
    $d = Swap-Nibbles $Packed.Substring(16, 4)
    $e = Swap-Nibbles $Packed.Substring(20)
    '{' + $a + '-' + $b + '-' + $c + '-' + $d + '-' + $e + '}'
}

function Get-RegistryValueOrEmpty($Key, [string]$Name) {
    try { (Get-ItemProperty -Path $Key -Name $Name).$Name } catch { $null }
}

$current = if ($ProductCode) { $ProductCode.Trim().ToUpperInvariant() } else { '' }
$packedUpgrade = ConvertTo-PackedGuid $UpgradeCode
Write-Log "start current=$current upgrade=$UpgradeCode packed=$packedUpgrade"
if (-not $packedUpgrade) { Write-Log 'no packed upgrade code; nothing done'; exit 0 }

$upgradeKey = "HKLM:\SOFTWARE\Classes\Installer\UpgradeCodes\$packedUpgrade"
# A missing key is not the end: a hand-cleaned 0.6.1 machine has no registration at all and is handled further down.
$packedProducts = @()
if (Test-Path $upgradeKey) {
    $packedProducts = @((Get-Item $upgradeKey).GetValueNames() | Where-Object { $_ -match '^[0-9A-Fa-f]{32}$' })
} else {
    Write-Log 'no UpgradeCodes entry under this upgrade code'
}
Write-Log "candidates=$($packedProducts -join ',')"

$removedProducts = @()
$installLocations = @()
foreach ($packed in $packedProducts) {
    $product = (ConvertFrom-PackedGuid $packed).ToUpperInvariant()
    if ($current -and $product -eq $current) { continue }
    Write-Log "removing $product"
    $arp = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$product"
    $location = Get-RegistryValueOrEmpty $arp 'InstallLocation'
    if ($location) { $installLocations += $location }

    if ($DryRun) { Write-Log "would remove $product (location=$location)"; $removedProducts += $product; continue }
    if ($Mode -eq 'full') {
        # The service has to go before its files: an auto-start service holds rseb-service.exe open.
        & "$env:SystemRoot\System32\sc.exe" stop rseb-service | Out-Null
        & "$env:SystemRoot\System32\sc.exe" delete rseb-service | Out-Null
        & "$env:SystemRoot\System32\schtasks.exe" /delete /tn rseb-recovery /f | Out-Null
    }

    Remove-Item -Path $arp -Recurse -Force
    Remove-Item -Path "HKLM:\SOFTWARE\Classes\Installer\Products\$packed" -Recurse -Force
    Remove-ItemProperty -Path $upgradeKey -Name $packed -Force
    $removedProducts += $product
    Write-Log "removed $product location=$location mode=$Mode"
}

# A hand-cleaned machine — the 0.6.1 case this fix exists for — can keep an Add/Remove Programs entry whose Windows
# Installer registration is already gone. No UpgradeCodes value points at it, so the loop above never sees it, yet
# Add/Remove Programs still shows a second SVA row. Those entries are removed here. In mode 'records' the service, the
# recovery task and the install tree are left to the new install (its own components overwrite and re-register them);
# mode 'full' removes them too, which is what a lab or an operator without an installer wants.
$orphans = @()
try {
    Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
        ForEach-Object {
            $code = $_.PSChildName
            if ($code -notmatch '^\{[0-9A-Fa-f-]{36}\}$') { return }
            if (-not ($_.DisplayName -like '*SVA*' -or $_.DisplayName -like 'rseb*')) { return }
            $packedOrphan = ConvertTo-PackedGuid $code
            if (-not (Test-Path "HKLM:\SOFTWARE\Classes\Installer\Products\$packedOrphan")) { $code }
        } | ForEach-Object { $orphans += $_ }
} catch { Write-Log "orphan scan failed: $($_.Exception.Message)" }
foreach ($code in ($orphans | Sort-Object -Unique)) {
    if ($DryRun) { Write-Log "would remove orphan ARP entry $code"; continue }
    Remove-Item -Path "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$code" -Recurse -Force
    Write-Log "removed orphan ARP entry $code"
}

$defaultTree = Join-Path $env:ProgramFiles 'SVA'
# W285 (2026-12-12): this script itself lives in the install tree now (`C:\Program Files\SVA`), because a script a
# standard user could replace ran as SYSTEM. The tree it runs from is therefore never removed here: it is this product's
# own install, written moments ago by InstallFiles, and deleting it would leave a half-installed machine.
#
# W293 (2026-12-12, measured): the first guard used `Split-Path -Parent $PSScriptRoot`, which for
# `C:\Program Files\SVA\legacy-cleanup.ps1` is `C:\Program Files` - so the "orphan tree" and `-Mode full` branches could
# delete the very install tree they were running from. The install directory **is** `$PSScriptRoot`; comparisons normalise
# the trailing separator and ignore case (`C:\PROGRAM FILES\SVA\` and `C:\Program Files\SVA` are one folder).
function Get-NormalisedTree([string]$Path) {
    if (-not $Path) { return '' }
    return $Path.Replace('/', '\').TrimEnd('\')
}
$installTree = Get-NormalisedTree $PSScriptRoot
function Test-IsInstallTree([string]$Path) {
    if (-not $Path) { return $false }
    return ((Get-NormalisedTree $Path) -eq $installTree)
}
$orphanService = [bool](Get-Service -Name 'rseb-service' -ErrorAction SilentlyContinue)
$orphanTree = Test-Path $defaultTree
Write-Log "orphan-state service=$orphanService tree=$orphanTree installed-tree=$((Test-Path $InstallFolder))"
# 0.7.0 (owner complaint 2026-12-01, measured on his machine): the earlier 0.7.0 package created these three files in
# the install folder with CopyFile rows, which no component owns. This package ships no such row, so Windows Installer
# leaves them behind for ever, and the owner wants no `rseb-*` file visible there. Exactly these three names are
# deleted; `sva-*` and any other name cannot match, and nothing outside the install folder is touched.
$leftoverOldNames = @('rseb-agent.exe', 'rseb-runtime.exe', 'rseb-launcher.exe')
$leftoverFolder = if ($InstallFolder) { $InstallFolder } else { Join-Path $env:ProgramFiles 'SVA' }
if (Test-Path -LiteralPath $leftoverFolder) {
    foreach ($name in $leftoverOldNames) {
        # Name guard, so a change to the list above cannot turn into a wildcard that catches a file of this build.
        if ($name -notmatch '^rseb-(agent|runtime|launcher)\.exe$') { continue }
        $path = Join-Path $leftoverFolder $name
        if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { continue }
        if ($DryRun) {
            Write-Log "would remove leftover old-name $name"
            continue
        }
        Remove-Item -LiteralPath $path -Force
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            Write-Log "could not remove leftover old-name $name"
        } else {
            Write-Log "removed leftover old-name $name"
        }
    }
}
if ($Mode -eq 'full' -and $orphans.Count -eq 0 -and $packedProducts.Count -eq 0 -and $orphanService) {
    & "$env:SystemRoot\System32\sc.exe" stop rseb-service | Out-Null
    & "$env:SystemRoot\System32\sc.exe" delete rseb-service | Out-Null
    & "$env:SystemRoot\System32\schtasks.exe" /delete /tn rseb-recovery /f | Out-Null
    Write-Log 'removed orphan service and recovery task'
}
if ($Mode -eq 'full' -and $packedProducts.Count -eq 0 -and $orphanTree) {
    if (Test-IsInstallTree $defaultTree) {
        Write-Log "kept $defaultTree (this script runs from it; it is this install's own tree)"
    } else {
        Remove-Item -Path $defaultTree -Recurse -Force
        Write-Log "removed orphan tree $defaultTree"
    }
}

if ($Mode -eq 'full') {
# The install tree goes only when no other registered product still names it.
foreach ($location in ($installLocations | Sort-Object -Unique)) {
    if (-not $location) { continue }
    $stillUsed = $false
    foreach ($key in @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*')) {
        foreach ($entry in (Get-ItemProperty $key)) {
            if ($entry.InstallLocation -eq $location) { $stillUsed = $true }
        }
    }
    if ($stillUsed) { Write-Log "kept $location (another product still names it)"; continue }
    if (Test-IsInstallTree $location) {
        Write-Log "kept $location (this script runs from it; it is this install's own tree)"
        continue
    }
    if ((Test-Path $location) -and ($location -like '*\SVA' -or $location -eq $InstallFolder)) {
        Remove-Item -Path $location -Recurse -Force
        Write-Log "removed tree $location"
    } else {
        Write-Log "kept $location (not an SVA folder)"
    }
}
}

if ($Mode -eq 'full' -and $LabCertThumbprint -match '^[0-9A-Fa-f]{40}$') {
    & "$env:SystemRoot\System32\certutil.exe" -delstore Root $LabCertThumbprint | Out-Null
    & "$env:SystemRoot\System32\certutil.exe" -delstore TrustedPublisher $LabCertThumbprint | Out-Null
    Write-Log "untrusted $LabCertThumbprint"
}

Write-Log "done mode=$Mode removed=$($removedProducts -join ',')"
exit 0


