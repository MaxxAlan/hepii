#Requires -Version 5.1
<#
  SVA-repair.ps1 - sua may bi ket "khong the restore" (2026-12-10, owner request).

  Mot lan bam tren desktop: hoi quyen quan tri (UAC), dong phien dang chay, khoi phuc may,
  khoi dong lai service, va noi ro ket qua bang tieng Viet. Khong xoa du lieu, khong go cai dat.

  Thu tu:
    1. dung sva-runtime / sva-agent / sva-browser-host / sva-launcher (neu con chay)
    2. dung service sva-service
    3. sva-reset.exe --recover-service   (khoi phuc tu snapshot dang giu lai)
    4. neu buoc 3 loi: sva-reset.exe --apply   (khoi phuc cuong buc tu bang feature)
    5. neu service chua dang ky: msiexec /fa <ProductCode> /qn  (sua ban cai)
    6. bat lai service va kiem tra trang thai
  Moi buoc ghi vao %ProgramData%\SVA\repair-log.txt de ho tro doc lai.
#>
[CmdletBinding()]
param([switch]$NoPause)

# 0.7.8 (4a): run from the system directory, so this script never holds the install tree or its tools folder open.
Set-Location $env:SystemRoot

$ErrorActionPreference = 'Continue'
$install = Split-Path -Parent $PSScriptRoot          # <cai dat>\tools -> <cai dat>
if (-not (Test-Path (Join-Path $install 'sva-reset.exe'))) { $install = 'C:\Program Files\SVA' }
$reset = Join-Path $install 'sva-reset.exe'

# W293 (2026-12-12, measured): the header below promised `%ProgramData%\SVA\repair-log.txt` and nothing wrote it, so a
# support call had only a console window that closes. Every line the script shows is appended to that file now - the same
# message, no extra data - and a failure to write must never stop the repair.
$logPath = Join-Path $env:ProgramData 'SVA\repair-log.txt'
function Write-RepairLog([string]$text) {
    try {
        New-Item -ItemType Directory -Force -Path (Split-Path $logPath) | Out-Null
        '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-ddTHH:mm:ssZ'), $text | Add-Content -Path $logPath -Encoding utf8
    } catch { }
}

function Say([string]$text, [string]$color = 'Gray') {
    Write-Host $text -ForegroundColor $color
    Write-RepairLog $text
}

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Host 'Can quyen quan tri de sua SVA. Bam Yes trong hop thoai Windows.' -ForegroundColor Yellow
    $self = $MyInvocation.MyCommand.Path
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$self`"")
    if ($NoPause) { $arguments += '-NoPause' }
    try {
        Start-Process -FilePath 'powershell.exe' -WorkingDirectory $env:SystemRoot -ArgumentList $arguments -Verb RunAs | Out-Null
    } catch {
        Write-Host 'Khong mo duoc cua so quan tri. Hay bam chuot phai vao bieu tuong va chon Run as administrator.' -ForegroundColor Red
        if (-not $NoPause) { Read-Host 'Bam Enter de dong' | Out-Null }
    }
    return
}

Say '=== Sua SVA: khoi phuc may va service ===' 'Cyan'

# 0. loai tru Windows Defender cho thu muc cai (W311): tren mot so may Windows Security cach ly sva-agent.exe (file Themida)
# ngay khi MSI dang chep, nen ca cai dat va sua chua deu hong. Buoc nay chay lai loai tru truoc khi sua file.
$svaDir = 'C:\Program Files\SVA'
$excluded = $false
try { Add-MpPreference -ExclusionPath $svaDir -ErrorAction Stop; $excluded = $true } catch { }
if (-not $excluded) {
    try {
        $key = 'HKLM:\SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths'
        New-Item -Path $key -Force | Out-Null
        New-ItemProperty -Path $key -Name $svaDir -Value 0 -PropertyType String -Force | Out-Null
        $excluded = (Get-ItemProperty -Path $key).$svaDir -ne $null
    } catch { }
}
if ($excluded) {
    Say ("Buoc 0/5: da them loai tru Windows Defender cho {0}." -f $svaDir) 'Green'
} else {
    Say 'Buoc 0/5: KHONG them duoc loai tru (Tamper Protection hoac chinh sach chan).' 'Yellow'
    Say '  Hay tu them: Windows Security > Bao ve chong virus va moi de doa > Quan ly thiet lap > Loai tru > Them thu muc' 'Yellow'
    Say ('  va chon {0} (ma SVA-123).' -f $svaDir) 'Yellow'
}

# 1. dong cac tien trinh con lai
# 0.7.8 (W310): 'sva_browser_host' (gach duoi) la ten tien trinh that cua cef\sva_browser_host.exe - ten co gach noi la
# file, khong phai process, nen no song sot buoc nay va giu DACL cua chinh no.
foreach ($name in 'sva-runtime', 'sva-agent', 'sva-browser-host', 'sva_browser_host', 'sva-launcher') {
    $processes = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
    if ($processes.Count -eq 0) { continue }
    $processes | ForEach-Object { try { $_.Kill() } catch { } }
}
Start-Sleep -Seconds 2

# 2. dung service
$service = Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue
if ($service) {
    Stop-Service -Name 'sva-service' -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
} else {
    Say 'Khong thay service sva-service (co the chua cai hoac da bi go).' 'Yellow'
}

# 3 + 4. khoi phuc
# 0.7.8 (W310): `--recover-service` can exit 0 without doing anything when the script runs as an administrator instead of
# SYSTEM, so a zero exit code is not evidence. It counts only when the service is registered afterwards (or, when it was
# missing before, when it is back); anything else falls through to `--apply`, which is the path that does the work.
$restored = $false
if (Test-Path $reset) {
    $serviceBefore = Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue
    Say 'Buoc 3/4: khoi phuc service (sva-reset --recover-service)...'
    $out = & $reset --recover-service 2>&1 | Out-String
    $exit = $LASTEXITCODE
    $serviceAfter = Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue
    $proved = ($null -ne $serviceAfter) -and (($null -ne $serviceBefore) -or ($exit -eq 0))
    if ($exit -eq 0 -and $proved) {
        $restored = $true
        Say '  -> service da dang ky va snapshot da phuc hoi.' 'Green'
    } else {
        Say ("  -> chua co bang chung phuc hoi (exit={0}, service truoc={1}, sau={2}); chay tiep --apply." -f $exit, [bool]($null -ne $serviceBefore), [bool]($null -ne $serviceAfter)) 'Yellow'
        Say 'Buoc 4/4: ap dung lai trang thai goc (sva-reset --apply)...'
        $out = & $reset --apply 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0 -and $null -ne (Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue)) { $restored = $true }
    }
} else {
    Say ("Khong thay {0} - ban cai co the da bi hong." -f $reset) 'Red'
}

# 5. sua ban cai neu service chua dang ky
if (-not (Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue)) {
    Say 'Service chua duoc dang ky. Dang sua ban cai (msiexec /fa)...'
    $product = $null
    foreach ($root in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall') {
        if (-not (Test-Path $root)) { continue }
        foreach ($key in Get-ChildItem $root -ErrorAction SilentlyContinue) {
            $props = Get-ItemProperty $key.PSPath -ErrorAction SilentlyContinue
            if ("$($props.DisplayName)" -match '^SVA') { $product = $key.PSChildName; break }
        }
        if ($product) { break }
    }
    if ($product) {
        $repair = Start-Process msiexec.exe -ArgumentList @('/fa', $product, '/qn', '/norestart') -Wait -PassThru
        if ($repair.ExitCode -eq 0) { $restored = $true }
    } else {
        Say 'Khong tim thay ban cai SVA trong danh sach ung dung. Can cai lai bang bo cai chinh thuc.' 'Red'
    }
}

# 6. bat lai service
$service = Get-Service -Name 'sva-service' -ErrorAction SilentlyContinue
if ($service) {
    Start-Service -Name 'sva-service' -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    $state = (Get-Service -Name 'sva-service').Status
    if ($state -ne 'Running') { $restored = $false }
}

Say ''
if ($restored) {
    Say 'Da sua xong. Hay mo lai SVA va bat dau thi.' 'Green'
    Say 'Neu van loi, khoi dong lai may mot lan roi thu lai.' 'Green'
} else {
    Say 'Chua sua duoc hoan toan.' 'Red'
    Say 'Viec can lam:' 'Red'
    Say '  1) Khoi dong lai may roi mo lai SVA.'
    Say '  2) Neu van loi, chay lai bieu tuong nay mot lan nua.'
    Say '  3) Van loi: go SVA bang "Remove SVA" trong Start Menu roi cai lai bang bo cai chinh thuc.'
    Say '  4) Bao bo phan ho tro va gui tep log ben duoi.' 'Red'
}
# W293: the file the header promises, named in the window so the person can attach it.
Say ("  Tep log: {0}" -f $logPath) 'Gray'
Say ''

if (-not $NoPause) {
    Read-Host 'Bam Enter de dong cua so nay' | Out-Null
}
