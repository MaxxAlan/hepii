# SPDX-License-Identifier: MPL-2.0
# Repair the recovery directory ACL during an install (0.6.5-fix, 2026-11-23).
#
# Measured on 2026-11-22/23: `rseb-service provision-config-key` (MSI step "Setting up this computer's exam keys")
# opens `C:\ProgramData\rseb-recovery-v1` and refuses a DACL it did not create — `RecoveryDirectory::open: recovery
# ACL is not protected` in install-error.txt. That is the same condition that broke the 0.6.1 removal with 1722, so a
# machine that got stuck there also fails the new install. The installer runs this before the provisioning step.
# Same three checks `packaging/repair-upgrade.ps1` does by hand: owner SYSTEM, protected DACL, only SYSTEM and
# Administrators, full control inherited by files. A directory that is already correct is left alone, and a failure
# is only logged: the custom action is Return="ignore".
#
# W293 (2026-12-12, measured): since W285 this script lives in `C:\Program Files\SVA`, not in ProgramData, and the log it
# wrote was `%ProgramData%\rseb\install-log\legacy-cleanup.log` - the **old** product folder and another script's log, so
# the repair's own line went where nothing reads it. It writes `%ProgramData%\SVA\install-log\repair-recovery-acl.log` now,
# and `$changed` below is the only state it carries: there is no `$scriptTree`, because this script deletes nothing.
param(
    [string]$Path = (Join-Path $env:ProgramData 'rseb-recovery-v1'),
    [string]$LogPath = ''
)

$ErrorActionPreference = 'Stop'

if (-not $LogPath) { $LogPath = Join-Path $env:ProgramData 'SVA\install-log\repair-recovery-acl.log' }
New-Item -ItemType Directory -Force -Path (Split-Path $LogPath) | Out-Null

function Write-Log([string]$Message) {
    "[{0}] recovery-acl: {1}" -f (Get-Date -Format 'yyyy-MM-ddTHH:mm:ssZ'), $Message |
        Add-Content -Path $LogPath -Encoding utf8
}

try {
    if (-not (Test-Path $Path)) { Write-Log "no $Path; nothing to repair"; exit 0 }
    $acl = Get-Acl $Path
    $wanted = @('NT AUTHORITY\SYSTEM', 'BUILTIN\Administrators')
    $before = ($acl.Access | ForEach-Object { "$($_.IdentityReference)=$($_.FileSystemRights)" }) -join '; '
    $changed = $false

    foreach ($rule in @($acl.Access)) {
        if ($rule.IdentityReference.Value -notin $wanted) {
            $acl.RemoveAccessRule($rule) | Out-Null
            $changed = $true
        }
    }
    if (-not $acl.AreAccessRulesProtected) {
        $acl.SetAccessRuleProtection($true, $false)
        $changed = $true
    }
    foreach ($identity in $wanted) {
        $rule = New-Object System.Security.AccessControl.FileSystemAccessRule(
            $identity, 'FullControl',
            [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit',
            [System.Security.AccessControl.PropagationFlags]::None,
            [System.Security.AccessControl.AccessControlType]::Allow)
        $acl.SetAccessRule($rule)
    }
    if ($acl.Owner -ne 'NT AUTHORITY\SYSTEM') {
        $acl.SetOwner([System.Security.Principal.NTAccount]'NT AUTHORITY\SYSTEM')
        $changed = $true
    }
    if ($changed) {
        Set-Acl -Path $Path -AclObject $acl
        $after = ((Get-Acl $Path).Access | ForEach-Object { "$($_.IdentityReference)=$($_.FileSystemRights)" }) -join '; '
        Write-Log "repaired before=[$before] after=[$after]"
    } else {
        Write-Log "already correct (owner=$($acl.Owner))"
    }
    exit 0
} catch {
    Write-Log "failed: $($_.Exception.Message)"
    exit 0
}
