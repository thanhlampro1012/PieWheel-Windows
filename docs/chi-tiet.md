# Hướng dẫn chi tiết

## Món tự thêm

Mỗi thực đơn có bảy hàng. Bấm ô **Miếng** để đổi miếng, bấm **Kiểu** để đổi loại món. Đánh dấu **Thay** để món đó chiếm luôn cả miếng.

| Kiểu | Trong config.json | Ví dụ |
| --- | --- | --- |
| Web | `url` | `https://translate.google.com`, thiếu `https://` thì tự thêm |
| Mở | `open` | đường dẫn file hoặc thư mục |
| Chạy | `run` | `notepad.exe {file}`, đường dẫn có dấu cách đặt trong `"…"` |
| Phím | `keys` | `Ctrl+Shift+T` |

`{text}` là chữ đang bôi đen, `{file}` là file đang chọn trong Explorer. Mỗi giá trị luôn được truyền thành một tham số.

Phím dùng được: `Ctrl` `Shift` `Alt` `Win` kèm chữ hoặc số, `F1` đến `F24`, mũi tên, `Home` `End` `PgUp` `PgDn` `Del` `Ins` `Esc` `Tab` `Space` `Enter`, `Plus` `Minus` `Period` `Comma` `Slash` `` ` `` `[` `]`, `PrtSc`, `PlayPause` `MediaNext` `MediaPrev` `VolUp` `VolDown` `VolMute`.

Sửa thẳng trong `config.json`:

```json
{ "label": "Chạy script", "slot": "6h", "kind": "run",
  "value": "powershell.exe", "args": "-File D:\\scripts\\x.ps1 \"{text}\"" }
```

Nên dùng `-File script.ps1 "{text}"`. Đừng dùng `-Command "... {text}"`, vì chữ bôi đen sẽ bị chạy như mã PowerShell.

Khi lấy thực đơn từ file của người khác, PieWheel liệt kê những món chạy chương trình, mở file hoặc mở link lạ rồi hỏi bạn trước. Trong cài đặt, thực đơn mới chỉ có hiệu lực sau khi bấm **Lưu**. Lấy từ menu khay thì lưu ngay.

## Dùng bằng bàn phím

`Tab` và `Shift+Tab` để đi tới lui, `Space` hoặc `Enter` để bấm, `Ctrl+Tab` để đổi trang, `Esc` để thoát danh sách món. Ở trang **Xếp bánh**: `Space` chọn một miếng, mũi tên tới miếng thứ hai, `Enter` để đổi chỗ.

## Cập nhật

PieWheel hỏi GitHub nhiều nhất một lần mỗi ngày. Bản đã cài tự tải, kiểm tra kích thước và SHA-256 rồi thay file lúc bạn không dùng. Bản chạy không cài chỉ báo có bản mới. Tắt được trong trang **Chung**.

## Đi cùng Dynamic Island

Khi [Dynamic-Island-Windows](https://github.com/thanhlampro1012/Dynamic-Island-Windows) đang chạy, thông báo của PieWheel hiện trên đó, nút chụp vùng của Island mở Soi chữ, còn ghi chú, hẹn giờ và mic do Island lo. Màu men của đĩa để ở **A** thì lấy theo màu của Island.

### Tìm tài liệu với Kensaku (Windows)

Trên Windows, mở PieWheel rồi thả ở cánh **Island** (mặc định ở 6 giờ) để gõ truy vấn. Giữ trên miếng để chọn **Tìm chữ chọn**, Ghi chú hoặc Mic. Nếu ứng dụng cung cấp văn bản bôi đen qua Windows UI Automation, chip đầu hiển thị một phần đoạn đó. Trong thực đơn Học tập, chip trên miếng Soi chữ cũng dùng được đoạn bôi đen. Sau OCR, nút tìm trên thẻ kết quả gửi nội dung nhận diện sang Island.

| Thao tác | Kết quả |
| --- | --- |
| Mở vòng | PieWheel gửi `prewarm` để Island khởi động Kensaku khi cần. |
| Chọn tìm tài liệu | PieWheel cho phép Island nhận focus, rồi gửi `document_search`. Island hiện tối đa sáu kết quả và nhớ bộ lọc. |
| Mũi tên, Enter, Space, Esc | Chọn, mở, xem trích đoạn hoặc quay về cửa sổ trước. |
| Ctrl+Enter, Ctrl+C, kéo tệp | Mở thư mục chứa, chép đường dẫn hoặc thả vào ứng dụng khác. |

Mục **Về PieWheel** trong menu khay hiển thị phiên bản PieWheel, đường dẫn file đang chạy, vị trí miếng Tài liệu trong bố cục hiện tại và kiểm tra Island có nhận yêu cầu tìm kiếm hay không.

Mở Kensaku một lần, chọn thư mục cần tìm và chờ tạo chỉ mục. Dùng bản Dynamic Island hỗ trợ `document_search`. Đặt `kensaku-cli.exe` cạnh file chạy của Island hoặc trên `PATH`. Có thể đặt biến môi trường `KENSAKU_CLI` thành đường dẫn tuyệt đối tới CLI. Với Kensaku portable, đặt CLI cạnh `kensaku.exe` và trỏ `KENSAKU_CLI` tới đó để dùng cùng chỉ mục. [Kensaku và CLI](https://github.com/yjid/kensaku)

Với cụm tiếng Việt gõ không dấu, Island bổ sung kết quả bằng cách đối chiếu cụm từ trong trích đoạn của tối đa sáu tài liệu ứng viên. Gõ có dấu để Kensaku tìm trực tiếp trong toàn bộ nội dung đã lập chỉ mục.

## macOS

Bản Mac có sáu miếng.

| Vị trí | Làm gì | Món thêm |
| --- | --- | --- |
| 12 giờ | Phóng to cửa sổ | Giữa, màn hình kế, thu nhỏ |
| 2 giờ | Soi chữ: đọc QR hoặc chữ tiếng Việt, tiếng Anh | Chụp vào clipboard, chữ đã đọc |
| 3 và 9 giờ | Nửa phải, nửa trái | 1/3, 2/3, giữa, phóng to hoặc thu nhỏ |
| 10 giờ | Văn bản | Từng kiểu sửa chữ |
| 6 giờ | Finder: Nộp bài. Trình duyệt: Chép link. VS Code: Sắp code. Còn lại: Mission Control | Ghi chú, mic và món riêng của ứng dụng |

- macOS không cho ứng dụng khác ghim hay làm mờ cửa sổ, nên miếng 12 giờ là Phóng to.
- Đổi phím mở sang `⌥Space`, `⌃⌥Space` hoặc ``⌥` `` trong Cài đặt.
- Biểu tượng trên thanh menu được ẩn sẵn. Mở lại PieWheel từ Spotlight để vào Cài đặt.
- Món **Ghi chú** ghi thêm vào `ghi_chu.md` trong thư mục dữ liệu.
- Trong thực đơn, ô ứng dụng nhận tên app (`Safari`) hoặc bundle id (`com.apple.Safari`). Phím `Win` nghĩa là `⌘`.
- Dữ liệu nằm ở `~/Library/Application Support/PieWheel/`.
