# PieWheel

Giữ CapsLock, một cái bánh hiện ra ngay chỗ con trỏ. Hất chuột về miếng bạn muốn rồi thả tay, thế là xong: cửa sổ dạt sang nửa màn hình, chữ trong ảnh được chép ra, bài tập được đổi tên đúng mẫu.

![Mở bánh, xem thêm món của một miếng rồi lấy miếng Soi chữ](docs/pie.gif)

Chạy trên Windows 10, 11 và macOS 11 trở lên. Miễn phí, mã nguồn mở. [Tải bản mới nhất](https://github.com/thanhlampro1012/PieWheel-Windows/releases/latest)

## Cách dùng

1. Giữ `CapsLock`. Trên Mac là `Option+Q`.
2. Đưa chuột về phía miếng cần dùng. Dừng lại một nhịp nếu muốn xem thêm món bên cạnh.
3. Thả phím. Muốn thôi thì đưa chuột về giữa rồi thả.

Bấm nhanh `CapsLock` vẫn bật tắt chữ hoa như thường. Khi bánh đang mở, gõ `1` đến `8` để chọn miếng, gõ `0` để làm lại việc vừa rồi. PieWheel tự im lặng khi bạn chơi game hoặc xem phim toàn màn hình.

## Tám miếng trên Windows

| Miếng | Làm gì | Món thêm |
| --- | --- | --- |
| 1. Ghim nổi | Giữ cửa sổ luôn nằm trên. Lăn chuột để làm mờ | Mờ 80%, 50%, rõ 100% |
| 2. Soi chữ | Khoanh một vùng để chép chữ, đọc mã QR hoặc lấy cả bảng | Ghim ảnh vùng đó, kính lúp, chữ đã đọc |
| 3. Nửa phải | Cho cửa sổ nằm nửa phải. Làm lại để còn một phần tư, rồi sang màn hình bên | 1/3, 2/3, giữa, thu nhỏ |
| 4. Theo app | Trong Explorer là Nộp bài, trong trình duyệt là Chép link, trong VS Code là Sắp code, còn lại là lấy mã màu và đo khoảng cách | Tùy ứng dụng |
| 5. Tài liệu | Tìm trong tài liệu của bạn, cần Dynamic Island | Tìm chữ đang chọn, ghi chú, mic |
| 6. Lịch sử | Mười lần soi chữ gần nhất | Bài đã nộp |
| 7. Nửa trái | Như miếng số 3, sang bên trái | 1/3, 2/3, giữa, phóng to |
| 8. Văn bản | Sửa chữ đang bôi đen: bỏ định dạng, đổi hoa thường, bỏ dấu, căn lại JSON | Chọn thẳng từng kiểu |

Không thích chỗ nào thì kéo miếng sang chỗ khác trong trang **Xếp bánh**.

![Trang Xếp bánh trong cài đặt](docs/xep-banh.png)

## Nộp bài

Chọn file trong Explorer rồi lấy miếng số 4.

- File được đổi tên theo mẫu của bạn, ví dụ `{MSSV}_{HoTen}_Lab{N}`. `{N}` tự tăng, `{ThuMuc}` là tên thư mục.
- Chọn nhiều file thì chúng được nén thành một file zip.
- Bài trùng tên nộp trước đó được cất vào `_DaNop`, không bị ghi đè.
- PieWheel báo trước nếu file trống, đang mở ở ứng dụng khác hoặc nặng quá 20 MB.
- Đường dẫn được chép sẵn để dán vào hộp chọn file của trang nộp bài.

## Thực đơn riêng cho từng ứng dụng

Có sẵn ba thực đơn: Học tập, Lập trình và Thiết kế. Bánh tự đổi thực đơn theo ứng dụng đang mở, hoặc lăn chuột ở giữa để đổi tay. Trong trang **Thực đơn**, bạn thêm món của mình: mở trang web, bấm tổ hợp phím, mở file hoặc chạy chương trình. Chưa nghĩ ra thì bấm kính lúp, có khoảng 190 món để chọn, gõ không dấu vẫn tìm được.

![Trang Thực đơn trong cài đặt](docs/thuc-don.png)

Cách viết lệnh, danh sách phím và file `config.json` nằm ở [hướng dẫn chi tiết](docs/chi-tiet.md).

## Cài đặt

**Windows.** Tải file `.exe` rồi chạy. Chọn **Yes** để cài cho tài khoản của bạn, không cần quyền quản trị. Chọn **No** để chạy luôn mà không cài. File chưa ký số nên Windows có thể cảnh báo. Bạn có thể so `Get-FileHash -Algorithm SHA256` với `SHA256SUMS.txt` ở trang tải.

**macOS.** Giải nén, kéo **PieWheel.app** vào Applications. Lần đầu bấm chuột phải rồi chọn **Open**, vì app chưa được Apple xác nhận. Cấp quyền Accessibility để PieWheel xếp cửa sổ, thêm Screen Recording nếu bạn dùng Soi chữ. Bản Mac có sáu miếng, [xem khác gì bản Windows](docs/chi-tiet.md#macos).

Gỡ PieWheel như mọi ứng dụng khác, trong Settings, Apps.

## Quyền riêng tư

- **Windows.** Hook chuột và bàn phím nhận diện thao tác kích hoạt, chuyển sự kiện tới cửa sổ PieWheel và không lưu hay gửi lịch sử gõ phím. Soi chữ dùng Windows OCR ngoại tuyến. Khi bạn chọn tìm tài liệu, PieWheel có thể chuyển chữ đã chọn hoặc kết quả OCR tới Island qua `WM_COPYDATA` trên cùng máy.
- **macOS.** App đăng ký phím nóng. Khi chạy ẩn, helper so mã phím và phím bổ trợ để mở PieWheel, không ghi lịch sử phím. OCR dùng Vision trên máy. Bản Mac tự xử lý HUD, ghi chú và mic.
- **Cập nhật.** Mỗi lần kiểm tra trên Windows gửi một GET tới `api.github.com/repos/thanhlampro1012/PieWheel-Windows/releases/latest` với User-Agent `PieWheel`. macOS gọi cùng API, thử tối đa 3 lần và dùng `GH_TOKEN` nếu biến này có giá trị. Tải bản mới là yêu cầu riêng. Cả hai bản kiểm tra nguồn tải, kích thước và SHA-256 trước khi thay ứng dụng.
- **Số lần dùng.** PieWheel đếm số lần bạn chọn từng miếng để hiện trong cài đặt. Số này nằm trong `usage.json` trên máy bạn, xóa được bất cứ lúc nào ở trang Xếp bánh.
- **Nhật ký.** `piewheel.log` ghi thời điểm, trạng thái chạy, cập nhật và lỗi. Windows ghi thêm thông tin panic hoặc ngoại lệ. macOS ghi cả tên hành động. Nếu log đã vượt 256 KiB, app xóa log cũ trước lần ghi tiếp theo. Thư mục mặc định là `%APPDATA%\PieWheel` trên Windows và `~/Library/Application Support/PieWheel` trên macOS. Biến `PIEWHEEL_DATA` có thể đổi vị trí này.

Xem [cách báo riêng lỗ hổng bảo mật](SECURITY.md).

## Đóng góp

Cách biên dịch và kiểm thử ở [docs/phat-trien.md](docs/phat-trien.md). Gặp lỗi, bạn mở một issue kèm **Nhật ký lỗi** trong menu khay, nhớ xóa thông tin riêng trước khi gửi.

## Giấy phép

[GPL-3.0-only](LICENSE). Một số module nền lấy từ [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows) (GPL-3.0). Chữ trong app dùng [Signika](https://github.com/googlefonts/Signika) và một bản rút gọn của [Paytone One](https://github.com/googlefonts/paytoneFont) đã đổi tên, cả hai theo SIL Open Font License, xem `assets/fonts`.
