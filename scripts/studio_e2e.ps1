param(
    [string]$Exe = "target\release\piewheel.exe",
    [string]$Dir = (Join-Path $env:TEMP "piewheel_e2e"),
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
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
}
"@
[S]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
if (Test-Path $Dir) { Remove-Item -Recurse -Force $Dir }
New-Item -ItemType Directory -Force $Dir | Out-Null
$env:APPDATA = $Dir
# Nhat ky nop bai mau cho tab Lich su.
New-Item -ItemType Directory -Force (Join-Path $Dir "PieWheel") | Out-Null
$log = '[{"time":"2026-12-01_0800","from":["C:\\x\\bai1.pdf"],"to":"C:\\x\\2212345.pdf"},{"time":"2026-12-09_0851","from":["C:\\x\\lab3.docx"],"to":"C:\\x\\2212345_NguyenVanA.docx","archived":"C:\\x\\_DaNop\\old.docx"}]'
[IO.File]::WriteAllText((Join-Path $Dir "PieWheel\submissions_log.json"), $log)
$p = Start-Process (Resolve-Path $Exe) -ArgumentList "--studio=profiles" -PassThru
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 150 -and $h -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 100
    $h = [S]::FindWindow("PieWheelStudio", [NullString]::Value)
}
if ($h -eq [IntPtr]::Zero) { Write-Host "FAIL: khong thay cua so Studio"; exit 1 }
$k = [S]::GetDpiForWindow($h) / 96.0
$fails = @()
function Check($ok, $what) { if (-not $ok) { $script:fails += $what; Write-Host "FAIL: $what" } else { Write-Host "ok: $what" } }
function Shot($name) {
    if (-not $Shots) { return }
    Start-Sleep -Milliseconds 300
    $r = New-Object S+RECT; [S]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc(); [S]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc)
    $bmp.Save((Join-Path $Dir $name))
}
function SetText($id, $t) { [S]::SendMessage([S]::GetDlgItem($h, $id), 0x000C, [IntPtr]::Zero, $t) | Out-Null }
# Toa do DIP (xem layout() trong src/studio.rs) -> pixel theo DPI.
function Click($x, $y) {
    $lp = [IntPtr](([int]($y * $k) -shl 16) -bor [int]($x * $k))
    [S]::SendMessage($h, 0x0200, [IntPtr]::Zero, $lp) | Out-Null  # WM_MOUSEMOVE
    [S]::SendMessage($h, 0x0202, [IntPtr]::Zero, $lp) | Out-Null  # WM_LBUTTONUP
}
function Key($hwnd, $vk) {
    [S]::PostMessage($hwnd, 0x0100, [IntPtr]$vk, [IntPtr]::Zero) | Out-Null  # WM_KEYDOWN
    Start-Sleep -Milliseconds 250
}
$ROW_Y = { param($i) 197 + $i * 34 }                  # tam hang hanh dong i
function KindRow($i) { Click 385 (& $ROW_Y $i) }
function PickRow($i) { Click 600 (& $ROW_Y $i) }
function Save { [S]::SendMessage($h, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
function Alive { [S]::FindWindow("PieWheelStudio", [NullString]::Value) -ne [IntPtr]::Zero }

Click 248 32; Shot "1_general.png"                    # tab Chung
Click 352 32; Shot "2_profiles.png"                   # tab Profiles

# Profile 0: doi ten, hang 2 = lenh chay, hang 3 = to hop phim sai -> Luu bi chan.
SetText 201 "Hoc tap (test)"
SetText 212 "Notepad"; KindRow 2; KindRow 2           # url -> open -> run
SetText 232 "notepad.exe {file}"
SetText 213 "Sai"; KindRow 3; KindRow 3; KindRow 3     # url -> open -> run -> keys
SetText 233 "Hyper+K"
Save
Shot "3_error.png"
Check (Alive) "Luu bi chan khi to hop phim sai"
SetText 233 "Ctrl+Shift+T"

# Them profile moi, dat mac dinh, roi xoa "Thiet ke" (dung truoc no).
Click 62 337                                          # + Them
SetText 201 "Moi"
SetText 202 "chrome.exe, msedge.exe"
SetText 210 "GitHub"; SetText 230 "github.com"
Click 62 409                                          # Dat lam mac dinh
Click 102 141; Click 142 337                          # chon profile 3 -> Xoa
Click 102 141                                         # chon lai "Moi" (gio o vi tri 3)

# Thu vien: hang 1 -> tim "khoa may" -> Enter.
PickRow 1
Shot "4_library.png"
SetText 301 "khoa may"
Start-Sleep -Milliseconds 200
Shot "5_search.png"
Key ([S]::GetDlgItem($h, 301)) 0x0D                   # Enter
# Ban phim: tu o "Ten nut" hang 1, Tab -> chip Canh, Space -> doi 6h -> 9h.
Key ([S]::GetDlgItem($h, 211)) 0x09                   # Tab
Key $h 0x20                                           # Space
Shot "6_keyboard.png"
Click 567 (& $ROW_Y 0)                                # cot sao hang 0 -> thay canh chinh
Shot "7_star.png"
Click 456 32                                          # tab Lich su
Shot "8_history.png"
Check (Alive) "Tab Lich su mo duoc"
Save
$p.WaitForExit(5000) | Out-Null
Check ($p.HasExited -and $p.ExitCode -eq 0) "Luu xong thi dong cua so"

$cfg = Get-Content (Join-Path $Dir "PieWheel\config.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$pr = $cfg.profiles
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
Check ($lock.slot -eq "9h") "Ban phim: Tab + Space doi canh (slot = $($lock.slot))"
Check ($cfg.active_profile -eq 2) "Profile mac dinh dich theo khi xoa (active = $($cfg.active_profile))"
Check (($pr[0].actions | Where-Object { $_.label -eq "" }).Count -eq 0) "Hang trong bi bo khi luu"
Check ($pr[2].actions[0].main -eq $true) "Cot sao: hang 0 thay canh chinh"
Check ((@($pr[0].actions | Where-Object { $_.main })).Count -eq 0) "Hang khac khong bi bat sao"

if ($fails.Count -gt 0) { Write-Host "E2E FAIL ($($fails.Count))"; exit 1 }
Write-Host "E2E OK"
exit 0
