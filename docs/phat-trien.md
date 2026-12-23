# Biên dịch và kiểm thử

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

File chạy: `target\release\piewheel.exe`.

Kiểm thử chạy thật (CI cũng chạy các bước này):

```powershell
Start-Process target\release\piewheel.exe -ArgumentList "--self-test" -Wait   # mở rồi đóng bánh
Start-Process target\release\piewheel.exe -ArgumentList "--soak" -Wait        # bắt rò rỉ GDI/USER sau 30 lần mở cửa sổ cài đặt
powershell -File scripts\studio_e2e.ps1 -Shots                                 # E2E cửa sổ cài đặt trên config tạm
powershell -File scripts\install_e2e.ps1                                       # cài, rồi gỡ, rồi cài lại, rồi tự cập nhật (đóng PieWheel đang chạy)
```

macOS (cần Xcode Command Line Tools):

```bash
cargo test && cargo clippy --all-targets -- -D warnings
# Thay <version> bằng phiên bản trong Cargo.toml, bỏ dấu < > và không thêm chữ v.
bash scripts/macos_bundle.sh <version> dist        #, rồi dist/PieWheel.app + zip (universal, ký ad-hoc)
dist/PieWheel.app/Contents/MacOS/piewheel --self-test --shot=/tmp/wheel.png
open -W -n dist/PieWheel.app --args --data=/tmp/pw --e2e=/tmp/pw/e2e   # E2E: OCR, nộp bài, Cài đặt, snap TextEdit, Text Tools
```

Cờ dev khác: `--preview-sub` (`--preview-sub=6h`), `--studio` (`--studio=profiles`), `--overlay=lens`, `--crash-test=panic|av` (kiểm tra ghi log sự cố), `--install` (cài không hỏi), `--uninstall [--quiet]`, `--update-now --pretend-version=0.0.1` (thử tự cập nhật).


Xem hình mà không cần mở app: `cargo test pie_shots -- --ignored` (đặt `PIE_SHOTS=<thư mục>`) vẽ cái bánh ra ảnh, `pie_film` vẽ từng khung của `docs/pie.gif`, còn `OV_SHOTS=<thư mục>` với `_shots` vẽ thẻ kết quả và lớp khoanh vùng. `PIEWHEEL_DARK=0|1` ép giao diện sáng hoặc tối.
