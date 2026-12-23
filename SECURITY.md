# Bảo mật PieWheel

## Phiên bản được hỗ trợ

PieWheel chỉ hỗ trợ bản phát hành ổn định mới nhất trên [GitHub Releases](https://github.com/thanhlampro1012/PieWheel-Windows/releases/latest). Hãy ghi rõ phiên bản và hệ điều hành khi báo lỗi.

## Báo cáo riêng tư

Dùng [GitHub Security Advisories](https://github.com/thanhlampro1012/PieWheel-Windows/security/advisories/new) hoặc chọn **Security → Report a vulnerability** trong repo. Nếu chưa thấy nút này, hãy mở một issue chỉ để đề nghị maintainer bật **Private vulnerability reporting**. Chờ kênh riêng được mở trước khi gửi chi tiết.

Không đăng công khai các bước tái hiện, mã khai thác, tệp nhạy cảm hay log chưa che thông tin riêng tư. Trong báo cáo riêng, hãy mô tả ảnh hưởng, điều kiện xảy ra và cách tái hiện tối thiểu với dữ liệu mẫu.

## Phạm vi ưu tiên

- Tự cập nhật trên Windows và macOS, từ chọn nguồn tải, kiểm tra tệp đến thay bản cài.
- Lấy thực đơn từ file JSON trên Windows, bao gồm khả năng bỏ qua bước xác nhận.
- Hành động `run`, xử lý tham số và dữ liệu từ vùng chọn hoặc đường dẫn tệp.

Chỉ lấy thực đơn từ nguồn bạn tin cậy. Kiểm tra lệnh và đối số trong JSON trước khi dùng, kể cả khi hộp thoại chỉ hiển thị một phần danh sách.
