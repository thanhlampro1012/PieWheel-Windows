# Changelog

## v3.0.0 (chưa phát hành)

Cái bánh giờ là bánh thật.

- Tám miếng có vỏ và nhân riêng, nằm trên đĩa men. Đĩa xoay nhẹ khi mở, miếng bạn chọn được nhấc ra khi thả tay.
- Gõ `0` khi bánh đang mở để làm lại việc vừa rồi.
- Cài đặt được vẽ lại, có giao diện sáng và tối theo Windows. Xếp bánh bằng cách kéo thẳng từng miếng, bấm một miếng để biết nó làm gì và bạn đã dùng bao nhiêu lần.
- Bảng Thực đơn chỉ hiện những hàng đang dùng. Danh sách món cho biết đang sửa hàng nào. Lưu bị lỗi thì con trỏ nhảy tới ô cần sửa.
- Đổi chỗ miếng bằng chuột hoặc bàn phím, xếp lại như ban đầu được. Sửa lỗi mất vị trí miếng và tùy chọn vẩy chuột phải khi lưu.
- Thẻ kết quả và lớp khoanh vùng không còn nháy, nhãn đọc rõ trên mọi nền.
- Lời nhắc và menu viết lại ngắn hơn, cả tiếng Việt lẫn tiếng Anh. SnapLens gọi là Soi chữ, profile gọi là thực đơn.
- Bản Mac dùng cùng màu nhân và đĩa men.
- Bỏ kiểu kính mờ lấy từ Dynamic Island. Màu và font của Island vẫn được dùng nếu bạn đã chọn.
- Kiểm thử cài đặt chạy trong thư mục tạm mới mỗi lần.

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
