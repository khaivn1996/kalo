# Kiến trúc và tiêu chí phát hành

```mermaid
flowchart LR
    A["Windows: chương trình Kola mở trình duyệt"]
    B["Web: trình duyệt của cùng máy"]
    A --> C["HTTP loopback · Axum"]
    B --> C
    C --> D["Inbox · kiểm tra dữ liệu, sắp xếp, trạng thái đã đọc"]
    D --> E["Dữ liệu mẫu trong RAM · giới hạn 100 tin/hội thoại"]
    F["Tích hợp thật: chưa có hợp đồng API"] -. "chưa kết nối" .-> D
```

## Các phần hiện có

- `src/main.rs`: khởi động, gắn loopback và mở trình duyệt trên Windows.
- `src/lib.rs`: lõi hộp thư, ghi nhận sự kiện và các tuyến HTTP.
- `web/`: giao diện co giãn, không cần thư viện JavaScript hay công đoạn build riêng.
- `tests/http.rs`: kiểm tra qua router. Kiểm thử đơn vị bao gồm Unicode, giới hạn bộ nhớ, lỗi hội thoại và lặp sự kiện.
- `.github/workflows/verify.yml`: định dạng, lint, kiểm thử và build cho Linux/Windows; xuất tệp thử nghiệm Windows khi CI chạy thành công.

## Điều kiện trước khi phát hành bản tích hợp thật

1. Xác minh hợp đồng API chính thức và quyền cần thiết bằng tài khoản thử riêng, bao gồm nhận/gửi, lịch sử và giới hạn phiên. Không suy ra quyền từ API đăng nhập.
2. Sau đó mới thêm lớp tích hợp, kho bền vững, đăng nhập, phân quyền theo hội thoại, quản lý phiên và đồng bộ thực giữa thiết bị. Kiểm thử mất mạng, sai thứ tự, gửi lại, trùng sự kiện và thu hồi phiên. Chưa bật bất cứ phần nào trong bản này.
3. Chạy end-to-end trên Windows và trình duyệt với dữ liệu được phép, dùng máy Windows thật để đo. Đối chiếu kích thước bộ cài cùng phạm vi, dung lượng sau cài, RAM toàn bộ cây tiến trình (bao gồm trình duyệt), khởi động nguội và độ trễ hiển thị. Ghi rõ phiên bản, thông số máy và kịch bản; lặp tối thiểu 10 lần, lấy trung vị và p95. Bản mẫu không so trực tiếp được với sản phẩm đầy đủ.
4. Mục tiêu 50× ít dòng không thể xác nhận bằng số dòng mã đã biên dịch. Nếu có nguồn gốc hợp lệ và cùng phạm vi tính năng, dùng cùng một công cụ đếm, loại mã sinh tự động, vendor và test ở cả hai bên.

Không có triển khai công khai hoặc kết quả so sánh 10× trong phiên bản này.

## Tải dữ liệu khi không có thay đổi

Giao diện dùng một snapshot chứa danh sách và hội thoại đang mở. Server trả `304 Not Modified` không có thân phản hồi khi bản đã xem vẫn còn mới, trước khi sao chép lịch sử hoặc tạo JSON. Giao diện tải lại lúc trình duyệt báo có mạng; polling vẫn dự phòng. Xác nhận đã đọc chỉ áp dụng tới phiên bản tin vừa thấy để tránh đánh dấu một tin vừa đến nhưng chưa hiển thị.

Bài thử Chromium bao gồm mất mạng ở một cửa sổ, phục hồi không phải tải lại thủ công, không nhân đôi tin, bộ đếm chưa đọc và Enter đang ghép dấu. Sự kiện gõ dấu được mô phỏng; vẫn cần kiểm tra với bộ gõ thật trên Windows. Giao diện chỉ đồng bộ các cửa sổ dùng chung một tiến trình cục bộ, không đồng bộ nhiều thiết bị.

Để đo lưu lượng, chạy `python tests/browser_demo.py <tệp-thực-thi> --measure-idle`. Bài thử nạp 100 tin giả và đếm GET, phản hồi 304 và byte thân phản hồi trong một cửa sổ đo 7,65 giây sau khi tải ban đầu. Chỉ số này không bao gồm HTTP header, không phải phép đo RAM/CPU và không so trực tiếp với ứng dụng nhắn tin đầy đủ.
