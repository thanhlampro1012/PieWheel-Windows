# Kế hoạch phát triển PieWheel (Windows Native Rust)

> File này dùng làm tài liệu khởi động cho cuộc trò chuyện mới tại workspace `d:\GITHUB\PieWheel`.

---

## 1. Tổng quan & Định vị hệ sinh thái
- **Tên dự án**: `PieWheel`
- **Mục tiêu**: Vòng tròn thao tác kính mờ (Radial Menu) bung ngay tại vị trí con trỏ chuột theo cơ chế **Giữ → Hất hướng → Thả (Flick-to-Select)** để xử lý cửa sổ, file nộp bài sinh viên, OCR, và văn bản trong `0.3s`.
- **Stack kỹ thuật**: Native **Rust + Win32 + Direct2D / DirectComposition / DirectWrite** (không Electron/WebView). Tham khảo mẫu kiến trúc, backdrop và renderer từ dự án anh em [`d:\GITHUB\DynamicRust`](file:///d:/GITHUB/DynamicRust).
- **Theme mặc định**: **GitHub Dark Dimmed** (`#22272e` nền chính, `#2d333b` card/cánh, `#444c56` viền, `#cdd9e5` chữ chính, `#768390` chữ phụ, `#539bf5` accent), giữ ngôn ngữ `VI | EN` (mặc định `vi`).
- **Hiệu năng mục tiêu**: Ẩn hoàn toàn khi rảnh (**0% GPU, < 6 MB RAM**); render 60–144Hz mượt khi bung vòng tròn.
- **Tách biệt với `Dynamic-Island-Windows`**:
  - `Dynamic-Island-Windows` (mép trên): Theo dõi trạng thái & thao tác 1s (Nhạc, Lyrics, Mic, Clipboard, Quick Capture, Timer, Thông báo).
  - `PieWheel` (quanh con trỏ chuột): Điều khiển cửa sổ, đổi tên nộp bài 1 chạm, OCR ảnh/PDF, xử lý đoạn chữ bôi đen, nút theo ngữ cảnh app (**0% trùng lặp**).

---

## 2. Môi trường local đã có sẵn
- **OS & Shell**: Windows 10/11, PowerShell 5.1 (`;` và `$LASTEXITCODE`, UTF-8 `encoding='utf-8'`).
- **Rust toolchain**: `stable-x86_64-pc-windows-gnu` (`rustc`, `cargo`, `clippy`) tại `%USERPROFILE%\.cargo\bin` (luôn prepend vào `PATH` khi chạy lệnh `cargo`). Lưu ý máy local không cài MSVC/`rc.exe`; file `.exe` chính thức kèm icon và `.msix` sẽ build qua **GitHub Actions** (`windows-latest`).
- **GitHub CLI**: `gh` đã đăng nhập tài khoản `thanhlampro1012` (đã có quyền `workflow`).

---

## 3. Thiết kế tính năng chính (6 cánh theo mặt đồng hồ)

| Vị trí | Tính năng | Chức năng chi tiết |
| :---: | :--- | :--- |
| **12h** | **Ghim nổi & Độ mờ cửa sổ** | Bật/tắt `Always on Top` (có viền sáng mỏng báo hiệu); cuộn chuột trên cánh này để chỉnh độ trong suốt cửa sổ (`30%–100%`). |
| **9h** | **Chia nửa trái** | Snap cửa sổ hiện tại sang nửa trái; hất lặp lại để chia góc `1/4` hoặc đẩy sang màn hình phụ bên trái. |
| **3h** | **Chia nửa phải** | Snap cửa sổ hiện tại sang nửa phải (đối xứng 9h; hất lặp lại để chia góc `1/4` / màn hình phụ phải). |
| **2h** | **SnapLens (OCR & QR offline)** | Kéo khoanh vùng bất kỳ trên ảnh, video, PDF khóa copy → dùng **Windows OCR API** (chạy offline 100%) bóc text, đọc mã QR, hoặc dịch đoạn dài hiện thẻ đọc cạnh chuột. |
| **10h** | **Text Tools** | Xử lý nhanh đoạn văn bản đang bôi đen: *Dán không định dạng (Plain Text)*, *Đổi HOA/thường*, *Bỏ dấu tiếng Việt*, *Format JSON*. |
| **6h** | **Cánh thông minh theo App** | Tự nhận diện cửa sổ active:<br>• **File Explorer**: **Đặt tên nộp bài 1 chạm** + *Mở Terminal tại thư mục* + *Copy Path*.<br>• **Chrome / Edge**: *Mở lại tab vừa tắt · Nhân đôi tab · Tắt tiếng tab*.<br>• **VS Code**: *Format · Bật/tắt Terminal · Tìm file*.<br>• **App khác**: *Kính lúp soi màu pixel (8x) + Thước đo `px`*. |
| **Tâm** | **Hủy** | Thả chuột ở tâm vòng tròn để đóng an toàn nếu lỡ kích hoạt. |

### Chi tiết tính năng trọng tâm cho sinh viên: Đặt tên nộp bài 1 chạm
- **Vấn đề giải quyết**: Thay thế thao tác tìm file cũ (`MSSV.pdf` / `MSSV_HoTen.pdf`) → đổi tên tạm → đổi tên file mới → tìm lại file để upload.
- **Cách hoạt động**:
  1. Cài sẵn `MSSV`, `HoTen` và các mẫu tên (`{MSSV}`, `{MSSV}_{HoTen}`, `{HoTen}_{MSSV}`).
  2. Chọn 1 file trong File Explorer → bung `PieWheel` → chọn mẫu:
     - Nếu trong thư mục đã có file trùng tên nộp cũ → tự động dời file cũ vào thư mục con `_DaNop/` kèm timestamp (ví dụ `_DaNop/2212345_NguyenVanA_2026-12-09_0851.pdf`), không bao giờ xóa đè mất bài cũ.
     - Đổi tên file mới (hoặc **nén `.zip`** tự động nếu đang chọn nhiều file cùng lúc) theo đúng mẫu, giữ nguyên phần mở rộng.
     - Tự copy đường dẫn đầy đủ của file vừa chuẩn bị vào Clipboard để `Ctrl + V` → `Enter` trực tiếp trên hộp thoại Upload của Canvas/Moodle/Classroom.
  3. Cung cấp 2 chế độ cấu hình: **Đổi tên trực tiếp** (cất bản cũ vào `_DaNop/`) hoặc **Tạo bản sao vào `NopBai/`** (giữ nguyên tên file gốc).

### Cơ chế kích hoạt an toàn
- **Mặc định (1 quy tắc duy nhất cho mọi thiết bị)**: **Giữ `CapsLock`** (> 150ms) → vòng tròn bung tại con trỏ → rê chuột / trượt 1 ngón touchpad về cánh → **thả `CapsLock`** để chạy (thả ở tâm = Hủy; click trái khi đang giữ cũng = chọn).
  - **Bấm nhanh `CapsLock`** vẫn bật/tắt chữ HOA như bình thường; giữ để mở PieWheel **không** làm đổi trạng thái HOA/thường.
  - Đang giữ `CapsLock` mà gõ phím khác ngay → xử lý như bấm `CapsLock` thường, giữ đúng thứ tự gõ.
- **Tùy chọn ẩn (bật trong Studio / `config.json`)**: `Alt + Chuột phải`, `Alt + Q` (hỗ trợ chạm nhanh: thả < 300ms ở tâm → vòng tròn đứng yên, click trái để chọn), giữ **nút chuột giữa (`>180ms`)**, **nút hông (`Mouse4`/`Mouse5`)**.
- Tự động bỏ qua khi ứng dụng đang chạy Fullscreen (game/phim).

---

## 4. Lộ trình triển khai cuốn chiếu (4 mốc)

1. **`v0.1` — Nền móng & Điều khiển cửa sổ**:
   - Khởi tạo Cargo project, Single-Instance mutex, Win32 transparent DirectComposition window, renderer Direct2D hình quạt 6 cánh (GitHub Dark Dimmed), animation lò xo mượt 60–144Hz, 0% GPU khi ẩn.
   - Hook kích hoạt an toàn (giữ `CapsLock` mặc định; `Alt + Chuột phải`, `Alt + Q` tùy chọn; fullscreen guard).
   - Hoàn thiện 3 cánh: `12h` (Pin Always on Top + Wheel Opacity), `9h` (Snap Trái), `3h` (Snap Phải).
2. **`v0.2` — Nộp bài 1 chạm & Text Tools**:
   - Đọc danh sách file đang chọn trong File Explorer (COM `IShellWindows` / `Shell.Application`).
   - Triển khai **Đặt tên nộp bài 1 chạm** (`_DaNop/` archive + auto `.zip` nhiều file + copy file path).
   - Hoàn thiện cánh `10h` **Text Tools** (Plain Text paste, HOA/thường, bỏ dấu tiếng Việt, Format JSON).
3. **`v0.3` — SnapLens (OCR/QR) & Kính lúp đo pixel**:
   - Overlay khoanh vùng màn hình + **Windows Media.Ocr** offline + đọc QR + dịch đoạn dài trong thẻ nổi cạnh con trỏ.
   - Kính lúp 8x lấy mã HEX/RGB + thước đo khoảng cách `px`.
   - *Ghi chú triển khai:* OCR dùng gói ngôn ngữ OCR đã cài trong Windows (chưa có gói `vi-VN` thì chữ Việt sẽ mất dấu); bộ giải mã QR tự viết (không thêm crate); nút **Dịch** mở Google Dịch trên trình duyệt (cần mạng — Windows không có API dịch offline). Kính lúp đặt ở cánh 6h khi cửa sổ đích không phải Explorer.
4. **`v1.0` — Context-Aware, Studio & Liên kết Dynamic Island**:
   - Cánh `6h` tự đổi nút theo `Chrome/Edge`, `VS Code`, `Explorer`.
   - Giao diện Studio (cài MSSV/Họ tên, mẫu tên, phím kích hoạt, `VI | EN`, Start with Windows).
   - *Bổ sung sau v2.0:* Studio có tab **Profiles** (thêm/xóa/đặt mặc định profile, app tự kích hoạt, 6 hành động mỗi profile; lệnh `run` gõ chung 1 ô, tách bằng `profiles::split_cmd`).
   - *v2.2:* thư viện ~190 hành động chia 11 nhóm (`src/presets.rs`) + tìm không dấu, hành động riêng xếp trước chip có sẵn, Studio dùng bằng bàn phím, danh sách profile cuộn/sắp xếp, nhập/xuất trong Studio; báo bản mới (WinHTTP, 1 lần/ngày), log sự cố (`src/crashlog.rs`), fallback WARP; CI chạy `--self-test`, `--soak`, `scripts/studio_e2e.ps1`.
   - *v2.3:* trình cài đặt nằm sẵn trong exe (`src/install.rs`: per-user, Start Menu, Settings → Apps, `--uninstall`), tự cập nhật (tải exe của release, kiểm kích thước + SHA-256, đổi tên `.old` rồi khởi động lại với `--wait`); CI chạy thêm `scripts/install_e2e.ps1`.
   - Kênh IPC nhẹ (Win32 `WM_COPYDATA` / Named Pipe) gửi thông báo HUD sang `Dynamic-Island-Windows`.
   - Thiết lập `.github/workflows/ci.yml` và `release.yml` tự build Release `.exe`.
   - *Ghi chú triển khai:* cánh 6h nhận app theo tên `.exe` — Explorer → Nộp bài (chưa có MSSV thì mở Studio), trình duyệt (Chrome/Edge/Cốc Cốc/Firefox/Brave…) → Copy link tab (`Ctrl+L` → `Ctrl+C` → `Esc`), VS Code/Cursor → Format (`Shift+Alt+F`), app khác → Kính lúp. Studio mở từ tray (hoặc `piewheel.exe --studio`); Start with Windows ghi `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\PieWheel`.
   - *Giao thức IPC → Island (v1):* `WM_COPYDATA` gửi tới cửa sổ class `DynamicRustNativeIsland`, `dwData = 0x50574845` (`"PWHE"`), `lpData` = JSON UTF-8 `{"v":1,"app":"PieWheel","kind":"info"|"error","title":"…","body":"…"}`. Island hiện HUD xong trả `1`; trả `0`/không chạy → PieWheel tự hiện balloon tray. Phía Island cần thêm handler (làm ở repo `Dynamic-Island-Windows`).

---

## 5. Đặc tả mở rộng lên `v2.0` (Tiếp nối sau `v1.0`)

Mục tiêu của **`v2.0`** là biến `PieWheel` từ một radial menu 6 cánh thành một **bộ điều phối thao tác 2 tầng theo ngữ cảnh**, giải quyết sâu hơn nữa nhu cầu học tập/code/thiết kế và đồng bộ 2 chiều với `Dynamic-Island-Windows`:

1. **Multi-Ring 2 tầng (Sub-Wheel mượt không rườm rà)**:
   - Hất vào 1 cánh rồi **giữ thêm ~220ms** (hoặc kéo qua bán kính vòng ngoài) → mở quạt phụ 3–4 hành động con xung quanh cánh đó; thả tay là chạy luôn, không cần bấm nhiều lần.
2. **Smart Profiles & Share JSON**:
   - Tạo 3 profile mặc định (**Học tập**, **Lập trình**, **Thiết kế**) + cho phép tự định nghĩa profile riêng.
   - Tự chuyển profile theo cửa sổ đang active (hoặc cuộn chuột tại **tâm vòng tròn** để đổi profile nhanh); hỗ trợ Export/Import `.json` để sao lưu hoặc chia sẻ cho bạn bè.
3. **Smart Submit Pro cho sinh viên**:
   - **Nhớ mẫu theo từng thư mục môn học**: tự lưu rule theo folder (vd thư mục `DSA` dùng `{MSSV}_{HoTen}_Lab{N}`, thư mục `BaoCao` dùng `{MSSV}`), hỗ trợ tự động tăng số `{N}` (`Lab1` → `Lab2`).
   - **Pre-Submit Check (Kiểm tra trước khi nộp)**: tự cảnh báo nếu file rỗng (`0 KB`), file đang bị khóa bởi Word/PDF reader, hoặc vượt ngưỡng dung lượng cài sẵn (vd `10 MB` / `20 MB`) trước khi đặt tên nộp.
   - **Nhật ký nộp bài (`submissions_log.json`)**: lưu lịch sử ngày giờ, tên gốc → tên đã nộp, và lối tắt mở nhanh thư mục `_DaNop/`.
4. **SnapLens Pro**:
   - **Floating Reference Pin (Ghim ảnh cắt nổi trên màn hình)**: ngoài OCR/QR, cho phép bấm *Ghim ảnh* để giữ nguyên vùng ảnh vừa khoanh nổi trên mọi cửa sổ (*Always on Top*) — cực tiện khi vừa nhìn đề bài / công thức / thiết kế vừa gõ code hoặc Word. Hỗ trợ lăn chuột zoom `50%–200%`, `Shift + Lăn` chỉnh độ mờ, double-click để đóng.
   - **Bóc bảng từ ảnh OCR → CSV / Markdown**: dựa trên tọa độ bounding box của `Windows.Media.Ocr` để gom chữ theo hàng/cột và copy thẳng thành bảng Markdown hoặc CSV dán vào Excel.
5. **Custom Actions & Script Runner**:
   - Cho phép người dùng tự gắn vào bất kỳ cánh/nhánh con nào: tổ hợp phím macro, mở URL/thư mục hay dùng, hoặc chạy script PowerShell/Python (ẩn cửa sổ console, nhận đường dẫn file/chữ đang chọn làm tham số).
6. **Đồng bộ 2 chiều với `Dynamic-Island-Windows`**:
   - Nâng cấp kênh IPC: `PieWheel` bắn sự kiện hoàn tất (*"Đã nộp Lab3_DSA → 2212345_NguyenVanA.pdf"*, *"Đã ghim ảnh tham chiếu"*, *"OCR 5 dòng"*) lên thanh Island HUD; đồng thời đọc chung cấu hình theme **GitHub Dark Dimmed**, accent color và font từ config của Island để cả 2 app đồng nhất 100%.

*Ghi chú triển khai v2.0:*
- **Vòng phụ:** giữ yên trên cánh 220ms → chip bung ra (hất nhanh vẫn chọn cánh chính). Preview: `piewheel.exe --preview-sub`.
- **Profiles:** `profiles` + `active_profile` trong `config.json`; cuộn chuột ở tâm để đổi; tray → *Xuất/Nhập profiles…*. Mỗi `actions[]` = `{label, slot: "6h", kind: keys|url|open|run, value, args}` (`args` nhận `{text}`, `{file}`), hiện thành chip trên cánh `slot`.
- **Smart Submit Pro:** `folder_templates` (thư mục → mẫu), biến `{ThuMuc}`, `{N}` tự tăng, `submit_max_mb`, nhật ký `%APPDATA%\PieWheel\submissions_log.json`.
- **SnapLens Pro:** nút *Ghim ảnh* và *Bảng MD/CSV* trên thẻ kết quả; chip 2h *Ghim vùng* ghim thẳng không OCR.
- **Island (chia việc, không trùng tính năng):** đọc `accentColor` + `fontFamily/fontScale/fontWeight` từ `%APPDATA%\DynamicRust\config.json` (icon tray đổi màu theo accent); thông báo PieWheel hiện trên HUD của Island qua `WM_COPYDATA` (Island ẩn → balloon); Text Tools báo `clip_quiet` để lịch sử Clip của Island không bị rác; nút *Chụp vùng* của Island mở SnapLens (`kind: snaplens`); Alt+RightClick lên Island không coi Island là cửa sổ đích. Island bỏ hết phím tắt toàn máy (`Ctrl+Shift+M/N/I`); *Ghi chú nhanh* / *Tắt mic* của Island mở bằng chip trên vòng phụ cánh 6h (`kind: quick_capture` / `mic_mute`). Phía Island: `src/piewheel_link.rs`.

---

## 6. Cách bắt đầu cho Claude Code (Từ `v0.1` → `v2.0`)
1. Đọc kỹ [`CLAUDE.md`](CLAUDE.md), `piewheel_plan.md` và thư mục `reference_dynamic_island/` (mã nguồn tham khảo lấy từ `Dynamic-Island-Windows`).
2. Hỏi nhanh người dùng tối đa 1–2 câu nếu cần (hoặc dùng mặc định hợp lý: repo `PieWheel-Windows`, chế độ giữ file gốc + tạo bản nộp vào `NopBai/` hoặc đổi tên trực tiếp kèm `_DaNop/`).
3. Khởi tạo Cargo project (`Cargo.toml`, `src/main.rs`) và xây dựng cuốn chiếu từ **`v0.1` → `v0.2` → `v0.3` → `v1.0` → `v2.0`**.
4. Sau mỗi mốc, bắt buộc chạy `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"; cargo test; cargo clippy --all-targets -- -D warnings; cargo build --release` và kiểm thử khởi chạy thực tế không lỗi.
