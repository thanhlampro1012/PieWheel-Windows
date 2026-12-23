param(
    [string]$Exe = "target\release\piewheel.exe",
    [string]$Dir = (Join-Path $env:TEMP ("piewheel_e2e_" + [Guid]::NewGuid().ToString('N'))),
    [switch]$Shots
)
# E2E cho Studio (tab Profiles + thu vien + ban phim) tren APPDATA tam -> khong dung config that.
# Chi gui message vao cua so test (SendMessage / PostMessage), KHONG dung SendInput.
# Exit 0 = dat, 1 = sai. Chay: powershell -File scripts\studio_e2e.ps1 [-Shots]
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class S {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
}
"@
[S]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
if ((Test-Path -LiteralPath $Dir) -and (Get-ChildItem -LiteralPath $Dir -Force)) { throw 'Thu muc E2E phai trong' }
$Dir = (New-Item -ItemType Directory -Force -Path $Dir).FullName
$env:APPDATA = $Dir
# Nhat ky nop bai mau cho tab Lich su.
New-Item -ItemType Directory -Force (Join-Path $Dir "PieWheel") | Out-Null
$log = '[{"time":"2026-12-01_0800","from":["C:\\x\\bai1.pdf"],"to":"C:\\x\\2212345.pdf"},{"time":"2026-12-09_0851","from":["C:\\x\\lab3.docx"],"to":"C:\\x\\2212345_NguyenVanA.docx","archived":"C:\\x\\_DaNop\\old.docx"}]'
[IO.File]::WriteAllText((Join-Path $Dir "PieWheel\submissions_log.json"), $log)
$p = Start-Process (Resolve-Path $Exe) -ArgumentList "--studio=profiles" -PassThru
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 150 -and $h -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 100
    $p.Refresh()
    if ($p.HasExited) { break }
    $h = $p.MainWindowHandle
}
if ($h -eq [IntPtr]::Zero) { Write-Host "FAIL: khong thay cua so Studio"; exit 1 }
$bounds = New-Object S+RECT
if (-not [S]::GetWindowRect($h, [ref]$bounds)) { throw 'Khong doc duoc khung Studio' }
$k = ($bounds.R - $bounds.L) / 720.0  # Studio tu thu nho neu vung lam viec hep
$fails = @()
function Check($ok, $what) { if (-not $ok) { $script:fails += $what; Write-Host "FAIL: $what" } else { Write-Host "ok: $what" } }
function Shot($name) {
    if (-not $Shots) { return }
    Start-Sleep -Milliseconds 300
    $r = New-Object S+RECT; [S]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $dc = $g.GetHdc()
        try { if (-not [S]::PrintWindow($h, $dc, 2)) { throw "PrintWindow: $name" } }
        finally { $g.ReleaseHdc($dc) }
        $bmp.Save((Join-Path $Dir $name))
    } finally { $g.Dispose(); $bmp.Dispose() }
}
function SetText($id, $t) { [S]::SendMessage([S]::GetDlgItem($h, $id), 0x000C, [IntPtr]::Zero, $t) | Out-Null }
# Toa do DIP (xem layout() trong src/studio.rs) -> pixel theo DPI.
function Click($x, $y, [switch]$Down, [switch]$Up) {
    $lp = [IntPtr](([int]($y * $k) -shl 16) -bor [int]($x * $k))
    [S]::SendMessage($h, 0x0200, [IntPtr]::Zero, $lp) | Out-Null  # WM_MOUSEMOVE
    if (-not $Up) { [S]::SendMessage($h, 0x0201, [IntPtr]1, $lp) | Out-Null }
    if (-not $Down) { [S]::SendMessage($h, 0x0202, [IntPtr]::Zero, $lp) | Out-Null }
}
function Key($hwnd, $vk) {
    [S]::PostMessage($hwnd, 0x0100, [IntPtr]$vk, [IntPtr]::Zero) | Out-Null  # WM_KEYDOWN
    Start-Sleep -Milliseconds 250
}
$ROW_Y = { param($i) 245 + $i * 34 }                  # tam hang hanh dong i
function Sec($i, [switch]$Down, [switch]$Up) {          # mieng banh o vi tri i (0 = 12h)
    $a = $i * [Math]::PI / 4
    Click (198 + 100 * [Math]::Sin($a)) (292 - 100 * [Math]::Cos($a)) -Down:$Down -Up:$Up
}
function MoveTo($x, $y) {
    $lp = [IntPtr](([int]($y * $k) -shl 16) -bor [int]($x * $k))
    [S]::SendMessage($h, 0x0200, [IntPtr]::Zero, $lp) | Out-Null
}
function KindRow($i) { Click 400 (& $ROW_Y $i) }
function PickRow($i) { Click 680 (& $ROW_Y $i) }
function Save { [S]::SendMessage($h, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
function Alive { [S]::IsWindowVisible($h) }

Click 108 72
Check ([S]::IsWindowVisible([S]::GetDlgItem($h, 101))) "Tab Chung hien o MSSV"
Shot "1_general.png"
Click 600 153                                         # tat CapsLock, khong con cach mo
Click 612 72
Save
Check ((Alive) -and [S]::IsWindowVisible([S]::GetDlgItem($h, 101))) "Loi kich hoat quay lai Chung"
Click 600 153
Click 276 72
Check ([S]::IsWindowVisible([S]::GetDlgItem($h, 201))) "Tab Profiles hien o ten"
Shot "2_profiles.png"

# Profile 0: doi ten, hang 2 = lenh chay, hang 3 = to hop phim sai -> Luu bi chan.
SetText 201 "Hoc tap (test)"
SetText 212 "Notepad"; KindRow 2; KindRow 2           # url -> open -> run
SetText 232 "notepad.exe {file}"
SetText 213 "Sai"; KindRow 3; KindRow 3; KindRow 3     # url -> open -> run -> keys
SetText 233 "Hyper+K"
Save
Shot "3_error.png"
Check (Alive) "Luu bi chan khi to hop phim sai"
$selection = [S]::SendMessage([S]::GetDlgItem($h, 233), 0x00B0, [IntPtr]::Zero, [IntPtr]::Zero)
Check ($selection.ToInt64() -eq (7 -shl 16)) "Chon dung o phim sai de sua"
SetText 233 "Ctrl+Shift+T"

# Them profile moi, dat mac dinh, roi xoa "Thiet ke" (dung truoc no).
Click 62 385                                          # + Them
SetText 201 "Moi"
SetText 202 "chrome.exe, msedge.exe"
SetText 210 "GitHub"; SetText 230 "github.com"
Click 62 457                                          # Dat lam mac dinh
Click 102 189; Click 142 385                          # chon profile 3 -> Xoa
Click 102 189                                         # chon lai "Moi" (gio o vi tri 3)

# Thu vien: hang 1 -> tim "khoa may" -> Enter.
PickRow 1
Shot "4_library.png"
SetText 301 "khoa may"
Start-Sleep -Milliseconds 200
Shot "5_search.png"
Key ([S]::GetDlgItem($h, 301)) 0x0D                   # Enter
# Ban phim: tu o "Ten nut" hang 1, Tab -> chip Canh, Space -> doi 4 -> 5.
Key ([S]::GetDlgItem($h, 211)) 0x09                   # Tab
Key $h 0x20                                           # Space
Shot "6_keyboard.png"
Click 647 (& $ROW_Y 0)                                # cot sao hang 0 -> thay canh chinh
Shot "7_star.png"
Click 444 72                                          # tab Lich su
Shot "8_history.png"
Check ((Alive) -and -not [S]::IsWindowVisible([S]::GetDlgItem($h, 201))) "Tab Lich su an o profile"
Click 612 72                                          # tab Bo cuc
Shot "9_wheel.png"
$configPath = Join-Path $Dir 'PieWheel\config.json'
$beforeCancel = (Get-FileHash -LiteralPath $configPath).Hash
Sec 3 -Down
Key $h 0x1B
Click 648 512 -Up
Check ((Alive) -and $beforeCancel -eq (Get-FileHash -LiteralPath $configPath).Hash) "Huy keo roi tha tren Luu khong doi config"
Sec 3
Key $h 0x1B
Check (Alive) "Esc huy chon canh, giu Studio mo"
Sec 3                                         # hai lan bam doi 4 va 5
Sec 4
Shot "9a_swap.png"
Click 276 72
Click 344 (& $ROW_Y 0)                                # 6h o vi tri 5 -> vi tri 6 (history)
Click 612 72
Click 70 512                                          # dat lai thu tu
Shot "9b_reset.png"
1..5 | ForEach-Object { Key $h 0x09 }                # 4 tab + canh 1
Key $h 0x20
Key $h 0x27
Key $h 0x0D                                          # ban phim doi 1 va 2
Shot "9c_keyboard.png"
Sec 0 -Down                                   # keo canh 1 sang 3
MoveTo 250 250
Shot "9d_dragging.png"
Sec 2 -Up
Click 540 437                                         # bat vay chuot phai
Shot "10_reordered.png"
Save
$p.WaitForExit(5000) | Out-Null
Check ($p.HasExited -and $p.ExitCode -eq 0) "Luu xong thi dong cua so"

$cfg = Get-Content (Join-Path $Dir "PieWheel\config.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$pr = $cfg.profiles
Check (($cfg.wheel_order -join ',') -eq '2,0,1,3,4,5,6,7') "Dat lai, doi bang ban phim va keo tha"
Check ($cfg.right_flick -eq $true) "Luu tuy chon vay chuot phai"
Check ($pr.Count -eq 3) "Con 3 profile sau khi xoa (co $($pr.Count))"
Check ($pr[0].name -eq "Hoc tap (test)") "Doi ten profile"
$np = $pr[0].actions | Where-Object { $_.label -eq "Notepad" }
Check ($np.kind -eq "run" -and $np.value -eq "notepad.exe" -and $np.args -eq "{file}") "Lenh chay tach dung chuong trinh + tham so"
$sai = $pr[0].actions | Where-Object { $_.label -eq "Sai" }
Check ($sai.kind -eq "keys" -and $sai.value -eq "Ctrl+Shift+T") "To hop phim da sua"
Check ($pr[2].name -eq "Moi" -and ($pr[2].apps -join ",") -eq "chrome.exe,msedge.exe") "Profile moi + danh sach app"
Check ($pr[2].actions[0].value -eq "https://github.com") "URL tu them https://"
$lock = $pr[2].actions[1]
Check ($lock.kind -eq "run" -and $lock.value -eq "rundll32.exe" -and $lock.args -eq "user32.dll,LockWorkStation") "Chon tu thu vien (Khoa may)"
Check ($lock.slot -eq "island") "Ban phim: Tab + Space doi canh (slot = $($lock.slot))"
Check ($pr[2].actions[0].slot -eq "history") "Hai lan bam doi cho va Profiles theo thu tu moi"
Check ($cfg.active_profile -eq 2) "Profile mac dinh dich theo khi xoa (active = $($cfg.active_profile))"
Check (($pr[0].actions | Where-Object { $_.label -eq "" }).Count -eq 0) "Hang trong bi bo khi luu"
Check ($pr[2].actions[0].main -eq $true) "Cot sao: hang 0 thay canh chinh"
Check ((@($pr[0].actions | Where-Object { $_.main })).Count -eq 0) "Hang khac khong bi bat sao"

if ($fails.Count -gt 0) { Write-Host "E2E FAIL ($($fails.Count))"; exit 1 }
Write-Host "E2E OK"
exit 0
