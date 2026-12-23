# Changelog

## Chưa phát hành

- Windows hiển thị số phím, màu và biểu tượng trên tám cánh. Vòng chọn và Studio tự thu nhỏ khi không đủ chỗ ở DPI cao.
- Trong Studio, có thể kéo thả, bấm hai cánh hoặc dùng bàn phím để đổi chỗ. Có thể đặt lại thứ tự cánh trước khi lưu. Sửa lỗi mất bố cục và tùy chọn vẩy chuột phải khi lưu.
- Profiles dùng số cánh theo bố cục hiện tại. Thư viện hiển thị hàng đang sửa và số kết quả. Khi lưu gặp lỗi, Studio chuyển đến mục cần sửa.
- Mỗi lần chạy Studio E2E mặc định dùng thư mục tạm mới. Khi truyền `-Dir`, chọn đường dẫn mới hoặc thư mục trống.

## v2.9.2 (2026-12-12)

- CI chạy thêm trên các nhánh feature và release. Khi phát hành, kiểm tra tag, lịch sử main, Clippy và bản chạy thử Windows. Đính kèm nội dung changelog và `SHA256SUMS.txt`.
- Chỉ nhận bản cập nhật từ đường dẫn phát hành của repo trên GitHub. Windows hỏi xác nhận khi nhập profile có hành động nhạy cảm.
- Sửa mô tả gói và nhúng thông tin phiên bản vào file EXE.
- Cập nhật hướng dẫn Windows, macOS, quyền riêng tư và báo lỗi bảo mật. Ngừng theo dõi cấu hình Serena và kế hoạch phát triển cục bộ.
- Thử lại khi mở vòng chọn nếu lần trước chưa đọc được theme của Island.
- Khi mở Studio, tự thu nhỏ để vừa vùng làm việc ở DPI cao. Căn vòng chọn theo từng trục trên màn hình hẹp.
- Giữ nguyên file cấu hình khi đọc lỗi, vượt giới hạn 256 KiB hoặc không thay thế được file. Sau khi sửa file, tải lại cấu hình trước khi lưu.
- Vòng PieWheel tôn trọng thiết lập giảm chuyển động của Island và Windows.

## v2.9.1 (2026-12-12)

- Windows cải thiện nhận diện Dynamic Island và hướng dẫn mở tính năng tìm tài liệu từ menu khay.
- Báo cho Island khi văn bản đã chọn hoặc kết quả OCR vượt giới hạn truy vấn.

## v2.9.0 (2026-12-12)

- Windows bổ sung vòng tám cánh, trang Bố cục có thể kéo thả, chọn bằng phím 1–8 và tùy chọn vẩy chuột phải.
- Mở bảng tài liệu của Dynamic Island từ cánh Island, văn bản đang chọn hoặc kết quả OCR. PieWheel báo Island làm nóng Kensaku khi mở vòng.
- Vòng dùng màu, phông chữ và preset kính của Island, có chuyển động mở và đóng theo thời gian.
