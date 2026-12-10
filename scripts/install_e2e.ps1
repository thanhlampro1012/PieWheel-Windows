param(
    [string]$Exe = "target\release\piewheel.exe",
    [string]$Dir = (Join-Path $env:TEMP "piewheel_install_e2e"),
    [switch]$SkipUpdate,
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')][string]$UpdateFromTag = "v2.3.2",
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')][string]$UpdateToTag
)
# E2E: install/uninstall the candidate, then upgrade from a verified published release.
# Chay tren LOCALAPPDATA / APPDATA tam (file + shortcut khong dung ban that).
# Registry entries must be absent at entry; cleanup removes only the test entries.
# Run on a disposable Windows account: HKCU registration is real.
$ErrorActionPreference = "Stop"
Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
"@
$RunKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$UnKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PieWheel"
$existingRun = (Get-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue).PieWheel

$fails = @()
function Check($ok, $what) { if (-not $ok) { $script:fails += $what; Write-Host "FAIL: $what" } else { Write-Host "ok: $what" } }
function MainWnd { [W]::FindWindow("PieWheelOverlay", "PieWheel") }
function WindowPid($h) {
    [uint32]$owner = 0
    if ($h -ne [IntPtr]::Zero) { [void][W]::GetWindowThreadProcessId($h, [ref]$owner) }
    return $owner
}
function InstalledProcesses {
    Get-Process -Name piewheel -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $inst }
}
function CloseInstalled {
    if (-not (WaitFor {
        $running = @(InstalledProcesses)
        if (!$running.Count) { return $true }
        $h = MainWnd
        if ((WindowPid $h) -in $running.Id) { [void][W]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) }
        return $false
    } 20)) { throw "Installed PieWheel did not exit before the next launch." }
}
function WaitFor($cond, $sec) {
    for ($i = 0; $i -lt $sec * 5; $i++) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 200 }
    return $false
}

if ((Test-Path $UnKey) -or $null -ne $existingRun -or (Get-Process -Name piewheel -ErrorAction SilentlyContinue)) {
    throw "Use a disposable Windows account: an existing PieWheel installation or process was found."
}
$Dir = Join-Path ([IO.Path]::GetFullPath($Dir)) ([guid]::NewGuid().ToString("N"))
$oldLocal = $env:LOCALAPPDATA
$oldRoaming = $env:APPDATA
$inst = "$Dir\local\Programs\PieWheel\PieWheel.exe"
$lnk = "$Dir\roaming\Microsoft\Windows\Start Menu\Programs\PieWheel.lnk"

function Install($binary) {
    $p = Start-Process $binary -ArgumentList "--install" -PassThru; $null = $p.Handle
    if (-not $p.WaitForExit(30000)) { throw "Installer did not exit." }
    Check ($p.ExitCode -eq 0) "--install thoat 0 (exit $($p.ExitCode))"
    Check (WaitFor {
        $running = @(InstalledProcesses)
        return $running.Count -eq 1 -and (WindowPid (MainWnd)) -eq $running[0].Id
    } 20) "Installed executable owns the overlay"
}

try {
    New-Item -ItemType Directory -Force "$Dir\local", "$Dir\roaming", "$Dir\dl" | Out-Null
    $env:LOCALAPPDATA = "$Dir\local"
    $env:APPDATA = "$Dir\roaming"
    $src = Join-Path "$Dir\dl" "PieWheel-Windows-test-x64.exe"
    Copy-Item (Resolve-Path $Exe) $src
    # 1) Cai dat
    Install $src
    Check (Test-Path $inst) "Chep exe vao LOCALAPPDATA\Programs\PieWheel"
    Check (Test-Path $lnk) "Shortcut Start Menu"
    $un = Get-ItemProperty $UnKey -ErrorAction SilentlyContinue
    Check ($un -and $un.DisplayName -eq "PieWheel" -and $un.UninstallString -like "*$inst*--uninstall") "Muc go cai dat trong Settings > Apps"
    $run = (Get-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue).PieWheel
    Check ($run -eq "`"$inst`"") "Tu khoi dong tro toi ban da cai"

    # 2) Go cai dat (giong Settings > Apps > Uninstall, che do quiet)
    $p = Start-Process $inst -ArgumentList "--uninstall", "--quiet" -PassThru; $null = $p.Handle
    if (-not $p.WaitForExit(30000)) { throw "Uninstaller did not exit." }
    Check ($p.ExitCode -eq 0) "--uninstall thoat 0 (exit $($p.ExitCode))"
    Check (WaitFor { -not (Test-Path "$Dir\local\Programs\PieWheel") } 15) "Xoa thu muc cai"
    Check (-not (Test-Path $lnk)) "Xoa shortcut"
    Check (-not (Test-Path $UnKey)) "Xoa muc Settings > Apps"
    Check ($null -eq (Get-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue)) "Tat tu khoi dong"
    Check (@(InstalledProcesses).Count -eq 0) "Ban da cai da thoat"

    # 3) Exercise the actual published older binary (no --pretend-version).
    if (-not $SkipUpdate) {
        if ($fails.Count) { throw "Install/uninstall assertions failed; cannot start a clean upgrade." }
        $repo = "thanhlampro1012/PieWheel-Windows"
        $api = "https://api.github.com/repos/$repo/releases"
        $headers = @{ "User-Agent" = "PieWheel-CI"; "Accept" = "application/vnd.github+json" }
        function Release($selector) {
            Invoke-RestMethod -Uri "$api/$selector" -Headers $headers -TimeoutSec 30
        }
        function Asset($release, $tag) {
            if ($release.tag_name -cne $tag) { throw "Release mismatch: expected $tag, found $($release.tag_name)." }
            $name = "PieWheel-Windows-$tag-x64.exe"
            $assets = @($release.assets | Where-Object { $_.name -ceq $name })
            if ($assets.Count -ne 1) { throw "Expected exactly one asset: $name" }
            $a = $assets[0]
            if ($a.digest -notmatch '^sha256:[a-fA-F0-9]{64}$' -or $a.size -le 0 -or
                $a.browser_download_url -cne "https://github.com/$repo/releases/download/$tag/$name") {
                throw "Expected a tagged x64 asset with size and SHA-256: $name"
            }
            return $a
        }
        function MatchesAsset($path, $asset) {
            $file = Get-Item -LiteralPath $path -ErrorAction SilentlyContinue
            if (!$file -or $file.Length -ne $asset.size) { return $false }
            try { return (Get-FileHash -LiteralPath $path -Algorithm SHA256 -ErrorAction Stop).Hash -eq $asset.digest.Substring(7) }
            catch { return $false } # swap may briefly lock or rename the installed file
        }
        function AssertLatest($tag, $asset) {
            # Production only reads /latest. If the release feed moves, fail explicitly instead of repinning silently.
            $latest = Release "latest"
            if ($latest.tag_name -cne $tag) { throw "Updater feed moved from pinned $tag to $($latest.tag_name); choose a new target and rerun." }
            $latestAsset = Asset $latest $tag
            if ($latestAsset.digest -ine $asset.digest -or $latestAsset.size -ne $asset.size) {
                throw "Updater feed asset changed for $tag; rerun with a verified release."
            }
        }

        if (-not $UpdateToTag) { $UpdateToTag = (Release "latest").tag_name }
        if ($UpdateToTag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$' -or
            [version]($UpdateToTag.Substring(1)) -le [version]($UpdateFromTag.Substring(1))) {
            throw "Expected stable release tags and a newer target (got $UpdateFromTag -> $UpdateToTag)."
        }
        $oldAsset = Asset (Release "tags/$UpdateFromTag") $UpdateFromTag
        $newAsset = Asset (Release "tags/$UpdateToTag") $UpdateToTag
        if ($oldAsset.digest -ieq $newAsset.digest) { throw "Source and target have the same digest." }
        AssertLatest $UpdateToTag $newAsset
        Write-Host "Pinned upgrade: $UpdateFromTag ($($oldAsset.digest)) -> $UpdateToTag ($($newAsset.digest))"
        $oldExe = Join-Path "$Dir\dl" $oldAsset.name
        Invoke-WebRequest -UseBasicParsing -Uri $oldAsset.browser_download_url -OutFile $oldExe -TimeoutSec 60
        if (-not (MatchesAsset $oldExe $oldAsset)) { throw "Downloaded source did not match its GitHub SHA-256 and size." }
        Install $oldExe
        if ($fails.Count -or -not (MatchesAsset $inst $oldAsset)) { throw "Could not establish the known installed source." }
        CloseInstalled

        AssertLatest $UpdateToTag $newAsset
        $logPath = "$Dir\roaming\PieWheel\piewheel.log"
        Remove-Item -LiteralPath $logPath -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $logPath) { throw "Upgrade log could not be cleared." }
        $trigger = Start-Process -FilePath $inst -ArgumentList "--wait", "--update-now" -PassThru
        $null = $trigger.Handle
        $triggerPid = $trigger.Id
        Write-Host "Forced updater PID: $triggerPid"
        if (-not (WaitFor { MatchesAsset $inst $newAsset } 75)) {
            AssertLatest $UpdateToTag $newAsset
            throw "Installed bytes never matched pinned $UpdateToTag SHA-256 and size."
        }
        Write-Host "ok: exact target SHA-256 and size installed"
        Check ($trigger.WaitForExit(15000)) "Forced updater PID exited"
        $marker = '(^|\s)--updated=' + [regex]::Escape($UpdateToTag) + '(\s|$)'
        Check (WaitFor {
            $owner = WindowPid (MainWnd)
            if ($owner -eq 0 -or $owner -eq $triggerPid) { return $false }
            $process = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId = $owner"
            if ($process.ExecutablePath -ne $inst -or $process.CommandLine -notmatch $marker) { return $false }
            Write-Host "Restart PID: $owner"
            return $true
        } 20) "Different PID owns installed overlay and was launched with exact --updated=$UpdateToTag"
        Check (WaitFor { -not (Test-Path -LiteralPath "$Dir\local\Programs\PieWheel\PieWheel.old") } 20) "Old executable cleaned up"
        $fromMarker = [regex]::Escape($UpdateFromTag)
        $toMarker = [regex]::Escape($UpdateToTag)
        Check (WaitFor {
            $log = Get-Content -LiteralPath $logPath -Raw -Encoding UTF8 -ErrorAction SilentlyContinue
            return ($log -match "PieWheel $fromMarker " -and $log -match "$toMarker [^\r\n]*$fromMarker" -and
                    $log -match ($toMarker + ':') -and $log -match "PieWheel $toMarker ")
        } 10) "Fresh log records old startup, update check, swap/restart and target startup"
        AssertLatest $UpdateToTag $newAsset
    }
}
catch {
    $logPath = "$Dir\roaming\PieWheel\piewheel.log"
    if (Test-Path -LiteralPath $logPath) { Get-Content -LiteralPath $logPath -Encoding UTF8 -Tail 30 | Write-Host }
    throw
}
finally {
    try { CloseInstalled }
    catch { InstalledProcesses | Stop-Process -Force -ErrorAction SilentlyContinue }
    $env:LOCALAPPDATA = $oldLocal
    $env:APPDATA = $oldRoaming
    Remove-Item $UnKey -Recurse -Force -ErrorAction SilentlyContinue
    Remove-ItemProperty $RunKey -Name PieWheel -ErrorAction SilentlyContinue
}

if ($fails.Count -gt 0) {
    $logPath = "$Dir\roaming\PieWheel\piewheel.log"
    if (Test-Path $logPath) { Write-Host "--- piewheel.log ---"; Get-Content $logPath -Encoding UTF8 -Tail 20 }
    Write-Host "INSTALL E2E FAIL ($($fails.Count))"; exit 1
}
Remove-Item -LiteralPath $Dir -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "INSTALL E2E OK"
exit 0
