# Kola · bản thử nghiệm

Giao diện chat tiếng Việt với lõi Rust, một chương trình nhúng toàn bộ HTML, CSS và JavaScript. **Chỉ có dữ liệu giả.** Không đăng nhập tài khoản bên ngoài, không gọi API bên ngoài, không gửi tin thật. Chương trình mặc định chỉ mở cổng trên địa chỉ loopback và tự chọn một cổng còn trống.

## Chạy thử

Cần Rust stable (edition 2024).

```sh
cargo run --locked --release
```

Mở địa chỉ mà Kola in ra. Trên Windows, Kola mặc định mở trình duyệt; dùng `cargo run --locked --release -- --no-open` để chỉ in địa chỉ. Có thể chạy thẳng `target/release/kola.exe` sau khi build trên Windows. Đóng tiến trình sẽ đóng bản thử nghiệm.

- Chọn hoặc tìm một cuộc trò chuyện trong danh sách.
- Soạn tin và bấm **Gửi**. Tin chỉ được lưu trong bộ nhớ của tiến trình.
- Bấm **Nhận tin mẫu**. Mỗi hội thoại có một sự kiện nhận cố định để thử xử lý trùng lặp.
- Mở địa chỉ đã in trong hai tab cùng máy để xem cùng một hộp thư. Các tab kiểm tra thay đổi bằng một yêu cầu có điều kiện và tự tải lại dữ liệu khi có mạng. Đây không phải đồng bộ nhiều thiết bị.
- Kola giới hạn lịch sử ở 100 tin/hội thoại và đặt lại toàn bộ dữ liệu khi tắt. Không đặt bản này sau reverse proxy hay mở cổng ra mạng: bản demo không có xác thực.

## Kiểm tra và cấu trúc

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Quy ước định dạng trong `.editorconfig`, Rust dùng `rustfmt`. Các ca hồi quy dùng dữ liệu giả. [Sơ đồ, phạm vi và kế hoạch đo](docs/architecture.md).

Kiểm thử trình duyệt tùy chọn sau khi build release: cài Playwright cho Python (`python -m pip install playwright`, `python -m playwright install chromium`), rồi chạy `python tests/browser_demo.py`. Có thể truyền đường dẫn tệp thực thi làm đối số đầu tiên.
