param(
    [string]$Exe = "target\release\piewheel.exe",
    [string]$Dir = (Join-Path $env:TEMP "piewheel_install_e2e"),
    [switch]$SkipUpdate
)
# E2E: cai dat -> go cai dat -> cai lai -> tu cap nhat tu GitHub Release.
# Chay tren LOCALAPPDATA / APPDATA tam (file + shortcut khong dung ban that).
# Registry HKCU (Uninstall\PieWheel, Run\PieWheel) la that -> sao luu ca hai truoc khi cai, khoi phuc trong finally.
# LUU Y: script dong PieWheel dang chay (WM_CLOSE). Exit 0 = dat, 1 = sai.
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
"@
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$UnKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PieWheel"
function Save-PieWheelRegistry {
    $snapshot = @{ RunValue = $null; Uninstall = $null }
    if (Test-Path -LiteralPath $RunKey) {
        $run = Get-Item -LiteralPath $RunKey
        if ($run.GetValueNames() -contains "PieWheel") {
            $snapshot.RunValue = $run.GetValue("PieWheel", $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $snapshot.RunKind = $run.GetValueKind("PieWheel")
        }
    }
    if (Test-Path -LiteralPath $UnKey) {
        $snapshot.Uninstall = Join-Path $env:TEMP ("PieWheel-uninstall-" + [guid]::NewGuid().ToString("N") + ".reg")
        reg.exe export (Get-Item -LiteralPath $UnKey).Name $snapshot.Uninstall | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Khong sao luu duoc $UnKey" }
        $snapshot.Hash = (Get-FileHash -LiteralPath $snapshot.Uninstall).Hash
    }
    return $snapshot
}

function Restore-PieWheelRegistry($snapshot) {
    try {
        if ($snapshot.Uninstall -and (Get-FileHash -LiteralPath $snapshot.Uninstall).Hash -ne $snapshot.Hash) {
            throw "Ban sao Registry da thay doi: $($snapshot.Uninstall)"
        }
        if (Test-Path -LiteralPath $UnKey) {
            Remove-Item -LiteralPath $UnKey -Recurse -Force
        }
        if ($snapshot.Uninstall) {
            reg.exe import $snapshot.Uninstall | Out-Null
            if ($LASTEXITCODE -ne 0) { throw "Khoi phuc that bai. Ban sao: $($snapshot.Uninstall)" }
            Remove-Item -LiteralPath $snapshot.Uninstall -Force
        }
    } finally {
        if ($null -ne $snapshot.RunValue) {
            if (-not (Test-Path -LiteralPath $RunKey)) { New-Item -Path $RunKey -Force | Out-Null }
            New-ItemProperty -LiteralPath $RunKey -Name PieWheel -Value $snapshot.RunValue -PropertyType $snapshot.RunKind -Force | Out-Null
        } elseif ((Test-Path -LiteralPath $RunKey) -and ((Get-Item -LiteralPath $RunKey).GetValueNames() -contains "PieWheel")) {
            Remove-ItemProperty -LiteralPath $RunKey -Name PieWheel
        }
    }
}

$fails = @()
function Check($ok, $what) { if (-not $ok) { $script:fails += $what; Write-Host "FAIL: $what" } else { Write-Host "ok: $what" } }
function MainWnd { [W]::FindWindow("PieWheelOverlay", "PieWheel") }
function CloseRunning {
    # Gui WM_CLOSE lap lai: ban vua khoi dong co the chua tao cua so.
    for ($i = 0; $i -lt 75; $i++) {
        if (@(Get-Process -Name piewheel -ErrorAction SilentlyContinue).Count -eq 0) { return }
        $h = MainWnd
        if ($h -ne [IntPtr]::Zero) { [W]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
        Start-Sleep -Milliseconds 200
    }
    Write-Host "WARN: PieWheel chua thoat sau 15 giay"
}
function RunningFrom($path) {
    @(Get-Process -Name piewheel -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $path }).Count -gt 0
}
function WaitFor($cond, $sec) {
    for ($i = 0; $i -lt $sec * 5; $i++) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 200 }
    return $false
}

# Moi lan dung thu muc rieng, khong xoa du lieu cua lan truoc.
$Dir = Join-Path $Dir ([guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force "$Dir\local", "$Dir\roaming", "$Dir\dl" | Out-Null
$env:LOCALAPPDATA = "$Dir\local"
$env:APPDATA = "$Dir\roaming"
$src = Join-Path "$Dir\dl" "PieWheel-Windows-test-x64.exe"
Copy-Item (Resolve-Path $Exe) $src
$inst = "$Dir\local\Programs\PieWheel\PieWheel.exe"
$lnk = "$Dir\roaming\Microsoft\Windows\Start Menu\Programs\PieWheel.lnk"

function Install {
    $p = Start-Process $src -ArgumentList "--install" -PassThru; $null = $p.Handle; $p.WaitForExit()
    Check ($p.ExitCode -eq 0) "--install thoat 0 (exit $($p.ExitCode))"
    Check (WaitFor { (RunningFrom $inst) -and ((MainWnd) -ne [IntPtr]::Zero) } 20) "Ban da cai dang chay tu thu muc cai"
}

CloseRunning
$registry = Save-PieWheelRegistry
try {
    # 1) Cai dat
    Install
    Check (Test-Path $inst) "Chep exe vao LOCALAPPDATA\Programs\PieWheel"
    Check (Test-Path $lnk) "Shortcut Start Menu"
    $un = Get-ItemProperty $UnKey -ErrorAction SilentlyContinue
    Check ($un -and $un.DisplayName -eq "PieWheel" -and $un.UninstallString -like "*$inst*--uninstall") "Muc go cai dat trong Settings > Apps"
    $run = (Get-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue).PieWheel
    Check ($run -eq "`"$inst`"") "Tu khoi dong tro toi ban da cai"

    # 2) Go cai dat (giong Settings > Apps > Uninstall, che do quiet)
    $p = Start-Process $inst -ArgumentList "--uninstall", "--quiet" -PassThru; $null = $p.Handle; $p.WaitForExit()
    Check ($p.ExitCode -eq 0) "--uninstall thoat 0 (exit $($p.ExitCode))"
    Check (WaitFor { -not (Test-Path "$Dir\local\Programs\PieWheel") } 15) "Xoa thu muc cai"
    Check (-not (Test-Path $lnk)) "Xoa shortcut"
    Check (-not (Test-Path $UnKey)) "Xoa muc Settings > Apps"
    Check ($null -eq (Get-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue)) "Tat tu khoi dong"
    Check (-not (RunningFrom $inst)) "Ban da cai da thoat"

    # 3) Tu cap nhat: gia lam ban 0.0.1 -> tai release moi nhat, kiem SHA-256, thay file, khoi dong lai.
    if (-not $SkipUpdate) {
        Install
        CloseRunning
        $rel = Invoke-RestMethod "https://api.github.com/repos/thanhlampro1012/PieWheel-Windows/releases/latest" -Headers @{ "User-Agent" = "PieWheel-CI" }
        $asset = $rel.assets | Where-Object { $_.name -like "*-x64.exe" } | Select-Object -First 1
        $want = ($asset.digest -replace "^sha256:", "").ToLower()
        Start-Process $inst -ArgumentList "--wait", "--pretend-version=0.0.1", "--update-now" | Out-Null
        $ok = WaitFor { (Test-Path $inst) -and ((Get-FileHash $inst -Algorithm SHA256).Hash.ToLower() -eq $want) } 60
        Check $ok "Tu cap nhat len $($rel.tag_name) (SHA-256 khop GitHub)"
        # Ban v2.2.0 chua biet --wait nen co the khong tu mo lai; tu v2.3.0 tro di phai mo lai.
        if ($rel.tag_name -ne "v2.2.0") {
            Check (WaitFor { RunningFrom $inst } 20) "Khoi dong lai sau khi cap nhat"
            Check (WaitFor { -not (Test-Path "$Dir\local\Programs\PieWheel\PieWheel.old") } 20) "Don file .old"
        }
        $log = Get-Content "$Dir\roaming\PieWheel\piewheel.log" -Raw -Encoding UTF8
        Check ($log -match [regex]::Escape($rel.tag_name)) "Nhat ky ghi phien ban moi"
    }
}
finally {
    try {
        CloseRunning
        Get-Process -Name piewheel -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir*" } | Stop-Process -Force
    } finally {
        Restore-PieWheelRegistry $registry
    }
}

if ($fails.Count -gt 0) {
    $logPath = "$Dir\roaming\PieWheel\piewheel.log"
    if (Test-Path $logPath) { Write-Host "--- piewheel.log ---"; Get-Content $logPath -Encoding UTF8 -Tail 20 }
    Write-Host "INSTALL E2E FAIL ($($fails.Count))"; exit 1
}
Write-Host "INSTALL E2E OK"
exit 0
