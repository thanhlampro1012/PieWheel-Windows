<div align="center">

# PieWheel

**Radial menu native cho Windows 10/11: Giữ CapsLock → Hất chuột → Thả**
*Snap cửa sổ · SnapLens OCR/QR · Text Tools · Nộp bài 1 chạm · Vòng phụ · Profiles · Kết hợp Dynamic Island*

<p>
  <a href="https://github.com/thanhlampro1012/PieWheel-Windows/actions/workflows/ci.yml">
    <img src="https://github.com/thanhlampro1012/PieWheel-Windows/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/License-GPL--3.0-ef4444" alt="License GPL-3.0" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078d4" alt="Windows 10/11" />
</p>

</div>

Viết bằng **Rust + Win32 + Direct2D / DirectComposition** (không Electron, không WebView). Khi vòng tròn ẩn: **0% GPU, khoảng 2 MB RAM**. Hỗ trợ DPI cao và nhiều màn hình.

---

## Cách dùng

1. **Giữ `CapsLock`** (> 150 ms): vòng tròn hiện tại con trỏ.
2. Rê chuột về một cánh.
3. **Thả `CapsLock`** để chạy. Thả ở tâm = hủy.

Bấm nhanh `CapsLock` vẫn bật/tắt chữ HOA như bình thường. Trong Studio có thể bật thêm `Alt + Chuột phải` và `Alt + Q`. PieWheel tự tắt khi có app chạy toàn màn hình (game, phim).

**Vòng phụ:** trỏ vào một cánh và **giữ yên ~220 ms** → các chip hành động con bung ra; thả trên chip để chạy.

## 6 cánh

| Cánh | Tính năng | Vòng phụ |
| :---: | :--- | :--- |
| **12h** | Ghim cửa sổ luôn ở trên; cuộn chuột để chỉnh độ mờ | Mờ 80% · 50% · 100% |
| **2h** | **SnapLens**: khoanh vùng → OCR (offline, Windows OCR), đọc QR, *Ghim ảnh* nổi trên màn hình, bóc bảng → Markdown/CSV | Ghim vùng · Kính lúp |
| **3h / 9h** | Chia cửa sổ nửa phải / trái (hất lặp lại → 1/4 màn hình, sang màn hình phụ) | Phóng to · Thu nhỏ |
| **10h** | **Text Tools** cho chữ đang bôi đen: Dán thuần · HOA/thường · Bỏ dấu · Format JSON | Chọn thẳng từng chế độ |
| **6h** | Theo app: **Explorer** → Nộp bài 1 chạm · **Trình duyệt** → Copy link tab · **VS Code** → Format · App khác → Kính lúp soi màu + thước đo px | Copy path · Terminal · Link Markdown · Command Palette… (+ Ghi chú nhanh · Tắt/bật mic khi có Island) |

## Nộp bài 1 chạm (cho sinh viên)

Chọn file trong Explorer → cánh 6h:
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

Mỗi profile có thể thêm hành động riêng, hiện thành chip trên vòng phụ.

**Sửa trong Studio → tab Profiles:** thêm / xóa / đặt profile mặc định, nhập tên app (`code.exe, chrome.exe`) và tối đa 6 hành động mỗi profile. Bấm chip *Cánh* / *Loại* để đổi; với loại *Chạy*, gõ lệnh kèm tham số trong 1 ô (đường dẫn có dấu cách đặt trong `"…"`). URL thiếu `https://` được tự thêm; lỗi (vd tổ hợp phím sai) hiện ở chân cửa sổ và không lưu.

Hoặc sửa thẳng trong `config.json`:

```json
{ "label": "Chạy script", "slot": "6h", "kind": "run",
  "value": "powershell.exe", "args": "-File D:\\scripts\\x.ps1 \"{text}\"" }
```

- `kind`: `keys` (vd `Ctrl+Shift+T`), `url`, `open` (file/thư mục), `run` (chạy ẩn console).
- `{text}` = chữ đang bôi đen, `{file}` = file đang chọn trong Explorer. Giá trị được escape để luôn là **1 tham số**.
- Nên dùng `-File script.ps1 "{text}"`, tránh `-Command "... {text}"`: với `-Command`, chữ bôi đen sẽ bị chạy như code PowerShell.
- Menu khay → *Xuất / Nhập profiles…* để sao lưu hoặc chia sẻ.

## Kết hợp với Dynamic Island

Nếu đang chạy [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows), hai app chia việc, không trùng tính năng:

| Việc | App đảm nhận |
| :--- | :--- |
| Thông báo kết quả (nộp bài, OCR, ghim ảnh…) | Hiện trên HUD của Island; Island ẩn thì PieWheel hiện balloon ở khay |
| Chụp vùng màn hình | SnapLens của PieWheel; nút *Chụp vùng* trên Island cũng mở SnapLens |
| Lịch sử clipboard | Island; Text Tools báo Island bỏ qua clipboard tạm để lịch sử không bị rác |
| Ghi chú nhanh & Hẹn giờ, Tắt/bật mic | Island; mở bằng chip trên vòng phụ cánh 6h của PieWheel (Island không chiếm phím tắt toàn máy nào) |
| Màu nhấn & font | Island Studio; PieWheel tự đọc theo, kể cả icon khay |

## Cài đặt & cấu hình

- Tải `PieWheel-Windows-<version>-x64.exe` ở mục **Releases**, chạy trực tiếp (không cần cài).
- Menu khay → **Studio**:
  - tab *Chung*: MSSV / Họ tên, mẫu tên, ngôn ngữ VI/EN, phím kích hoạt, khởi động cùng Windows;
  - tab *Profiles*: profile và hành động riêng.
- Cấu hình đầy đủ: `%APPDATA%\PieWheel\config.json` (menu khay → *Mở config.json*).

## Build từ source

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

File chạy: `target\release\piewheel.exe`. Các cờ dev: `--self-test`, `--preview-sub` (`--preview-sub=6h`), `--studio` (`--studio=profiles`), `--overlay=lens`.

## Giấy phép

[GPL-3.0-only](LICENSE). Một số module nền tham khảo từ [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows) (GPL-3.0).
