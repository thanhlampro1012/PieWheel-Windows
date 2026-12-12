<div align="center">

# PieWheel

**Radial menu native cho Windows 10/11 và macOS: Giữ phím → Hất chuột → Thả**
*Snap cửa sổ · SnapLens OCR/QR · Text Tools · Nộp bài 1 chạm · Vòng phụ · Profiles · Kết hợp Dynamic Island*

<p>
  <a href="https://github.com/thanhlampro1012/PieWheel-Windows/actions/workflows/ci.yml">
    <img src="https://github.com/thanhlampro1012/PieWheel-Windows/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/License-GPL--3.0-ef4444" alt="License GPL-3.0" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078d4" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Platform-macOS%2011%2B-555555" alt="macOS 11+" />
</p>

</div>

Viết bằng **Rust + Win32 + Direct2D / DirectComposition** (không Electron, không WebView). Khi vòng tròn ẩn: **0% GPU, khoảng 2 MB RAM**. Hỗ trợ DPI cao và nhiều màn hình.

---

## Cách dùng

1. **Giữ `CapsLock`** (> 150 ms): vòng tròn hiện tại con trỏ.
2. Rê chuột về một cánh.
3. **Thả `CapsLock`** để chạy. Thả ở tâm = hủy.

Bấm nhanh `CapsLock` vẫn bật/tắt chữ HOA như bình thường. Trong Studio có thể bật thêm `Alt + Chuột phải` và `Alt + Q`. PieWheel tự tắt khi có app chạy toàn màn hình (game, phim).

**Vòng phụ:** trỏ vào một cánh và **giữ yên ~220 ms** → các chip hành động con bung ra; thả trên chip để chạy. Hành động bạn tự gắn (xem *Profiles*) đứng trước, chip có sẵn lấp chỗ còn lại (tối đa 6 chip/cánh).

## Tám cánh mặc định trên Windows

| Cánh | Tính năng | Vòng phụ |
| :---: | :--- | :--- |
| **12h** | Ghim cửa sổ luôn ở trên; cuộn chuột để chỉnh độ mờ | Mờ 80% · 50% · 100% |
| **2h** | **SnapLens**: khoanh vùng → OCR (offline, Windows OCR), đọc QR, *Ghim ảnh* nổi trên màn hình, bóc bảng → Markdown/CSV | Ghim vùng · Kính lúp |
| **3h / 9h** | Chia cửa sổ nửa phải / trái (hất lặp lại → 1/4 màn hình, sang màn hình phụ) | Phóng to · Thu nhỏ |
| **10h** | **Text Tools** cho chữ đang bôi đen: Dán thuần · HOA/thường · Bỏ dấu · Format JSON | Chọn thẳng từng chế độ |
| **6h** | Island · Tìm tài liệu | Tìm chữ chọn · Ghi chú · Mic |
| **7h30** | Lịch sử SnapLens | Nhật ký nộp bài |
| **4h30** | Theo app: **Explorer** → Nộp bài 1 chạm · **Trình duyệt** → Copy link tab · **VS Code** → Format · App khác → Kính lúp soi màu + thước đo px | Copy path · Terminal · Link Markdown · Command Palette… (+ Ghi chú nhanh · Tắt/bật mic khi có Island) |

## Nộp bài 1 chạm (cho sinh viên)

Chọn file trong Explorer rồi dùng cánh theo ứng dụng (mặc định ở 4h30).
- Đổi tên theo mẫu, ví dụ `{MSSV}_{HoTen}`, `{MSSV}_{HoTen}_Lab{N}`. `{N}` tự tăng (Lab2 → Lab3), `{ThuMuc}` = tên thư mục.
- Mỗi thư mục môn học nhớ mẫu riêng (`folder_templates`).
- Chọn nhiều file → tự nén `.zip`.
- Bài cũ trùng tên được cất vào `_DaNop/` kèm thời gian, **không bao giờ ghi đè**.
- Kiểm tra trước khi nộp: file rỗng, file đang mở trong Word/PDF, file quá lớn (mặc định 20 MB).
- Đường dẫn file được copy sẵn để dán vào hộp thoại upload.
- Nhật ký nộp bài + mở nhanh `_DaNop/` từ menu khay.

Chưa có MSSV thì PieWheel mở **Studio** để điền trước.

## Profiles & Custom Actions

Có 3 profile mặc định: **Học tập**, **Lập trình**, **Thiết kế**. Profile tự đổi theo app đang dùng (Word, VS Code, Figma…). Cuộn chuột ở tâm vòng tròn để đổi tay.

Mỗi profile gắn được hành động riêng vào bất kỳ cánh nào, hiện thành chip trên vòng phụ — **không cố định**, bạn tự chọn.

**Studio → tab Profiles:**
- Thêm / xóa / sắp xếp (▲▼) / đặt profile mặc định (★), tối đa 30 profile; nhập tên app (`code.exe, chrome.exe`) để tự chọn profile.
- 7 hàng hành động mỗi profile. Bấm **…** ở cuối hàng để mở **thư viện ~190 hành động** chia nhóm theo nhu cầu, có ô tìm kiếm (gõ không dấu được: `khoa may`, `wifi`, `ctrl+t`):

  | Nhóm | Ví dụ |
  | :--- | :--- |
  | Cửa sổ | Task View, Snap trái/phải, Desktop ảo mới/kế, Kính lúp |
  | Hệ thống | Khóa máy, Task Manager, Emoji, Clipboard, Chụp vùng, Quay màn hình, Gõ bằng giọng |
  | Cài đặt Win | Wi-Fi, Bluetooth, Âm thanh, Màn hình, Ánh sáng đêm, Windows Update |
  | Nhạc & âm | Phát/Dừng, Bài kế/trước, Tăng/giảm/tắt âm, Spotify |
  | Trình duyệt | Mở lại tab, Ẩn danh, Tải xuống, Zoom, DevTools |
  | Soạn thảo | Dán thuần, Chèn link, Chỉ số trên/dưới, Xóa định dạng |
  | Lập trình | Palette, Terminal, Comment, Đổi tên biến, Dời dòng |
  | File & thư mục | Thư mục mới, Copy đường dẫn, Downloads, AppData |
  | Web · Học tập · Ứng dụng | Gmail, ChatGPT, Claude, Classroom, Desmos, Word, Excel… |

- Hoặc tự gõ: bấm chip *Cánh* / *Loại* để đổi; loại *Chạy* gõ lệnh kèm tham số trong 1 ô (đường dẫn có dấu cách đặt trong `"…"`). URL thiếu `https://` được tự thêm; lỗi (vd tổ hợp phím sai) hiện ở chân cửa sổ và không lưu.
- *Nhập… / Xuất…* ở chân trang để sao lưu hoặc chia sẻ profile.
- Dùng được hoàn toàn bằng bàn phím: `Tab` / `Shift+Tab` di chuyển, `Space` / `Enter` bấm, `↑↓` chọn trong danh sách, `Ctrl+Tab` đổi tab, `Esc` thoát thư viện.

Tổ hợp phím hỗ trợ: `Ctrl` `Shift` `Alt` `Win` + chữ/số, `F1`–`F24`, mũi tên, `Home` `End` `PgUp` `PgDn` `Del` `Ins` `Esc` `Tab` `Space` `Enter`, `Plus` `Minus` `Period` `Comma` `Slash` `` ` `` `[` `]`, `PrtSc`, phím media `PlayPause` `MediaNext` `MediaPrev` `VolUp` `VolDown` `VolMute`.

Hoặc sửa thẳng trong `config.json`:

```json
{ "label": "Chạy script", "slot": "6h", "kind": "run",
  "value": "powershell.exe", "args": "-File D:\\scripts\\x.ps1 \"{text}\"" }
```

- `kind`: `keys` (vd `Ctrl+Shift+T`), `url`, `open` (file/thư mục), `run` (chạy ẩn console).
- `{text}` = chữ đang bôi đen, `{file}` = file đang chọn trong Explorer. Giá trị được escape để luôn là **1 tham số**.
- Nên dùng `-File script.ps1 "{text}"`, tránh `-Command "... {text}"`: với `-Command`, chữ bôi đen sẽ bị chạy như code PowerShell.

## Kết hợp với Dynamic Island

Nếu đang chạy [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows), hai app chia việc, không trùng tính năng:

| Việc | App đảm nhận |
| :--- | :--- |
| Thông báo kết quả (nộp bài, OCR, ghim ảnh…) | Hiện trên HUD của Island; Island ẩn thì PieWheel hiện balloon ở khay |
| Chụp vùng màn hình | SnapLens của PieWheel; nút *Chụp vùng* trên Island cũng mở SnapLens |
| Lịch sử clipboard | Island; Text Tools báo Island bỏ qua clipboard tạm để lịch sử không bị rác |
| Ghi chú nhanh & Hẹn giờ, Tắt/bật mic | Island; mở bằng chip trên vòng phụ cánh 6h của PieWheel (Island không chiếm phím tắt toàn máy nào) |
| Màu nhấn & font | Island Studio; PieWheel tự đọc theo, kể cả icon khay |

### Tìm tài liệu với Kensaku (Windows)

Trên Windows, mở PieWheel rồi thả ở cánh **Island** (mặc định ở 6 giờ) để gõ truy vấn. Giữ trên cánh để chọn **Tìm chữ chọn**, Ghi chú hoặc Mic. Nếu ứng dụng cung cấp văn bản bôi đen qua Windows UI Automation, chip đầu hiển thị một phần đoạn đó. Trong profile Học tập, chip trên cánh SnapLens cũng dùng được đoạn bôi đen. Sau OCR, nút tìm trên thẻ SnapLens gửi nội dung nhận diện sang Island.

| Thao tác | Kết quả |
| --- | --- |
| Mở vòng | PieWheel gửi `prewarm` để Island khởi động Kensaku khi cần. |
| Chọn tìm tài liệu | PieWheel cho phép Island nhận focus, rồi gửi `document_search`. Island hiện tối đa sáu kết quả và nhớ bộ lọc. |
| ↑↓, Enter, Space, Esc | Chọn, mở, xem trích đoạn hoặc quay về cửa sổ trước. |
| Ctrl+Enter, Ctrl+C, kéo tệp | Mở thư mục chứa, chép đường dẫn hoặc thả vào ứng dụng khác. |

Menu khay **Giới thiệu và kết nối Island** hiển thị phiên bản PieWheel, đường dẫn file đang chạy, vị trí cánh Island trong bố cục hiện tại và kiểm tra Island có nhận yêu cầu tìm kiếm hay không.

Trong **Studio → Bố cục**, kéo cánh sang vị trí mới rồi lưu. Phím 1–8 chọn vị trí theo chiều kim đồng hồ từ 12 giờ khi vòng đang mở. Cùng trang này có tùy chọn vẩy chuột phải từ 40 px.

Mở Kensaku một lần, chọn thư mục cần tìm và chờ tạo chỉ mục. Dùng bản Dynamic Island hỗ trợ `document_search`. Đặt `kensaku-cli.exe` cạnh file chạy của Island hoặc trên `PATH`. Có thể đặt biến môi trường `KENSAKU_CLI` thành đường dẫn tuyệt đối tới CLI. Với Kensaku portable, đặt CLI cạnh `kensaku.exe` và trỏ `KENSAKU_CLI` tới đó để dùng cùng chỉ mục. [Kensaku và CLI](https://github.com/yjid/kensaku)

Với cụm tiếng Việt gõ không dấu, Island bổ sung kết quả bằng cách đối chiếu cụm từ trong trích đoạn của tối đa sáu tài liệu ứng viên. Gõ có dấu để Kensaku tìm trực tiếp trong toàn bộ nội dung đã lập chỉ mục.

## Cài đặt & cấu hình

- Tải `PieWheel-Windows-<version>-x64.exe` ở mục **Releases** rồi chạy. PieWheel hỏi **"Cài PieWheel vào máy?"**:
  - **Yes** → cài cho riêng tài khoản này (không cần admin) vào `%LOCALAPPDATA%\Programs\PieWheel`, có shortcut Start Menu, tự khởi động cùng Windows, tự cập nhật; gỡ ở **Settings → Apps → PieWheel**.
  - **No** → chạy dạng portable, không hỏi lại (muốn cài sau: menu khay → *Cài đặt vào máy…*).
- File chưa ký số nên lần đầu Windows SmartScreen có thể cảnh báo: bấm **More info → Run anyway**.
- Menu khay → **Studio**:
  - tab *Chung*: MSSV / Họ tên, mẫu tên, ngôn ngữ VI/EN, phím kích hoạt, khởi động cùng Windows, tự động cập nhật;
  - tab *Profiles*: profile và hành động riêng.
- Lần đầu chạy, PieWheel hiện hướng dẫn ngắn và mở Studio.
- **Thông báo kiểu Island:** kết quả (nộp bài, OCR, ghi chú, mic…) hiện thành một viên tối ở giữa mép trên màn hình rồi tự ẩn sau khoảng 2 giây, giống HUD của Dynamic Island bên Windows. Có thể tắt để dùng Notification Center.

**Ghi chú nhanh & mic** (thay phần Dynamic Island trên Windows): chip *Ghi chú* mở hộp nhập, lưu kèm giờ vào `ghi_chu.md`; chip *Mic* tắt mic hoặc bật lại đúng mức cũ.

**Ẩn icon thanh menu (mặc định, RAM khi nghỉ ~1,6 MB):** sau 20 giây không dùng, PieWheel giao phím nóng cho helper nhỏ `piewheel-hotkey` (không dùng AppKit) rồi tắt giao diện. Bấm phím là vòng tròn hiện lại (lần đầu chậm hơn khoảng 0,2 giây). Muốn mở Cài đặt thì mở lại PieWheel từ Spotlight hoặc Applications.

**Tự cập nhật:** tối đa 1 lần/ngày PieWheel đọc release mới nhất trên GitHub (không gửi thông tin cá nhân).
  - Bản đã cài: tự tải file `.exe`, so **kích thước + SHA-256** với mã GitHub công bố, thay file khi bạn không dùng vòng tròn / Studio rồi tự khởi động lại. Sai ở bước nào thì giữ nguyên bản cũ.
  - Bản portable: chỉ báo có bản mới.
  - Menu khay → *Kiểm tra bản mới…* để kiểm tra ngay (hỏi trước khi cập nhật); tắt trong Studio → *Tự động cập nhật*.
- **Báo lỗi:** sự cố (crash) được ghi vào `%APPDATA%\PieWheel\piewheel.log` kèm vị trí lỗi; menu khay → *Nhật ký PieWheel* để mở và gửi kèm khi báo lỗi.
- Cấu hình đầy đủ: `%APPDATA%\PieWheel\config.json` (menu khay → *Mở config.json*).

## macOS

Bản macOS dùng chung lõi logic với bản Windows (chọn cánh, vòng phụ, snap, Text Tools, QR, profile), giao diện vẽ bằng **AppKit + CoreGraphics + CoreText** (không thêm thư viện ngoài).

**Cài đặt:**
1. Tải `PieWheel-macOS-v<version>-universal.zip` ở mục **Releases** (chạy được trên cả Apple Silicon lẫn Intel), giải nén rồi kéo **PieWheel.app** vào *Applications*.
2. App chưa được Apple công chứng (notarize) nên lần đầu: **chuột phải → Open → Open**.
3. Khi được hỏi, cấp quyền **Accessibility** (để snap cửa sổ và gửi phím tắt). Nếu muốn dùng SnapLens, cấp thêm quyền **Screen Recording**. Cả hai đều có lối tắt trong menu của icon trên thanh menu.

**Cách dùng:** giữ **`⌥Q`** (Option+Q), hất chuột về một cánh, rồi thả `Q`. Có thể đổi sang `⌥Space`, `⌃⌥Space` hoặc ``⌥` `` trong Cài đặt. Mở lại PieWheel (Spotlight / Applications) để vào Cài đặt.

| Cánh | macOS | Vòng phụ |
| :---: | :--- | :--- |
| **12h** | Phóng to cửa sổ (lấp vùng làm việc) | Giữa · Màn hình kế · Thu nhỏ |
| **2h** | **SnapLens**: kéo chọn vùng → đọc QR, nếu không có QR thì OCR (Vision, tiếng Việt + Anh) → copy chữ | Chụp ảnh vào clipboard · Lịch sử 10 kết quả |
| **3h / 9h** | Chia nửa phải / trái (hất lặp lại → 1/4 → màn hình kề) | 1/3 · 2/3 · Giữa · Phóng to/Thu nhỏ |
| **10h** | Text Tools cho chữ đang chọn: Dán thuần · HOA/thường · Bỏ dấu · Format JSON | Chọn thẳng từng chế độ |
| **6h** | Theo app: **Finder** → **Nộp bài** (file đang chọn) · **Trình duyệt** → Copy link tab · **VS Code** → Format · App khác → Mission Control | Copy path · Terminal · Nhật ký nộp · Link Markdown · Command Palette · **Ghi chú nhanh** · **Tắt/bật mic** |

**Cửa sổ Cài đặt** (menu → *Cài đặt…*, tự mở lần đầu chạy):
- **Chung:** ngôn ngữ, phím kích hoạt, màu nhấn, khởi động cùng máy, tự cập nhật, ẩn icon thanh menu, thông báo kiểu Island. Chân cửa sổ có nút *Thư mục dữ liệu* và *Thoát PieWheel*.
- **Nộp bài:** MSSV, họ tên, mẫu tên file (nút *Xem* để xem trước), chế độ nộp, giới hạn MB.
- **Profiles:** thêm / xoá profile, app áp dụng, tối đa 10 hành động (cánh, loại, giá trị, ★ ghim).

**Menu trên thanh menu** còn có: chế độ Text Tools, profile, lịch sử SnapLens, hướng dẫn sử dụng, cấp quyền, sửa `config.json`, mở thư mục dữ liệu, kiểm tra bản mới.

**Tự cập nhật:** tải zip từ Releases, so **kích thước + SHA-256** với GitHub, thay `PieWheel.app` rồi tự mở lại. Sai bước nào thì giữ bản cũ.

Profile dùng chung định dạng với Windows. Trên Mac:
- `apps` nhận bundle id (`com.apple.Safari`) hoặc tên app (`Safari`).
- Phím `Win` = `⌘`, viết `Cmd+…` hay `Option+…` đều được.

Dữ liệu được lưu tại `~/Library/Application Support/PieWheel/`.

**Hạn chế so với Windows:**
- macOS không cho ghim hay làm mờ cửa sổ của app khác, nên cánh 12h đổi thành Phóng to.
- Dynamic Island là app riêng chỉ có trên Windows. Bản Mac tự làm phần liên quan: HUD thông báo kiểu Island, *Ghi chú nhanh*, *Tắt/bật mic*, còn màu nhấn chọn trong Cài đặt.
- RAM khi nghỉ (đo bằng *Physical footprint*, CI đo mỗi lần build):
  - **Ẩn icon (mặc định):** khoảng **1,6 MB**.
  - **Bật icon thanh menu:** khoảng 9,8 MB. Riêng icon đã tốn khoảng 3 MB, và một app AppKit rỗng có icon cũng đã 9,7 MB.

## Build từ source

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

File chạy: `target\release\piewheel.exe`.

Kiểm thử chạy thật (CI cũng chạy các bước này):

```powershell
Start-Process target\release\piewheel.exe -ArgumentList "--self-test" -Wait   # mở/đóng vòng tròn
Start-Process target\release\piewheel.exe -ArgumentList "--soak" -Wait        # bắt rò rỉ GDI/USER sau 30 lần mở Studio
powershell -File scripts\studio_e2e.ps1 -Shots                                 # E2E Studio trên config tạm
powershell -File scripts\install_e2e.ps1                                       # cài → gỡ → cài lại → tự cập nhật (đóng PieWheel đang chạy)
```

macOS (cần Xcode Command Line Tools):

```bash
cargo test && cargo clippy --all-targets -- -D warnings
bash scripts/macos_bundle.sh 2.8.0 dist        # → dist/PieWheel.app + zip (universal, ký ad-hoc)
dist/PieWheel.app/Contents/MacOS/piewheel --self-test --shot=/tmp/wheel.png
open -W -n dist/PieWheel.app --args --data=/tmp/pw --e2e=/tmp/pw/e2e   # E2E: OCR, nộp bài, Cài đặt, snap TextEdit, Text Tools
```

Cờ dev khác: `--preview-sub` (`--preview-sub=6h`), `--studio` (`--studio=profiles`), `--overlay=lens`, `--crash-test=panic|av` (kiểm tra ghi log sự cố), `--install` (cài không hỏi), `--uninstall [--quiet]`, `--update-now --pretend-version=0.0.1` (thử tự cập nhật).

## Giấy phép

[GPL-3.0-only](LICENSE). Một số module nền tham khảo từ [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows) (GPL-3.0).
