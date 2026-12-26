# WorkHub · Sun PhuQuoc Airways

Ứng dụng Windows (Rust + Slint + WebView2) cho điều phối bay.

## Tạo file exe
1. Upload toàn bộ nội dung thư mục này lên repo (gồm cả `.github`, `.cargo`, `Cargo.lock`), nhánh `main`.
2. Tab **Actions** → workflow **Build WorkHub** → chờ chạy xong.
3. Tải artifact `WorkHub-SunPQ` → giải nén được `workhub.exe`.

Máy chạy cần WebView2 Runtime (có sẵn trên Windows 11 và phần lớn Windows 10) và `curl.exe` (có sẵn từ Windows 10).

## Bảng Lọc chuyến bay
- **Trạng thái**: lấy tín hiệu ADS-B từ [adsb.lol](https://adsb.lol) (dữ liệu ODbL) theo callsign `SPQ` + số hiệu.
  Nhãn «theo lịch» nghĩa là không có tín hiệu, app ước tính theo STD/STA trong crewlist, **không phải xác nhận tàu đã đáp**.
  Bấm vào trạng thái để mở Flightradar24.
- **OFP / GD**: bấm «Kiểm tra OFP & GD» (cần SharePoint Bridge cổng 8765).

## Lịch trực (chạy trong app)
Trang nằm ở `src/schedule/` (schedule.html, config.js, exceljs.min.js). Dữ liệu lịch vẫn đọc/ghi trên repo `dispatchpqc/crewlist-dsp-asst`.
Sửa giao diện lịch thì sửa file ở đây rồi build lại. Link đăng ký off gửi nhân viên vẫn trỏ về trang GitHub Pages, nên **đừng tắt Pages**
và nhớ cập nhật cả hai nơi khi đổi trang lịch. Admin cần nhập lại token GitHub một lần trong app.

## Thông báo mail / Teams / Viber
- Outlook và Teams được mở ẩn sau khi đăng nhập app. Cần đăng nhập mỗi tab một lần và bật thông báo trên màn hình trong cài đặt của Outlook/Teams.
- Popup hiện ở góc phải dưới qua biểu tượng khay. Nếu không thấy, kiểm tra Windows Settings → Notifications và chế độ Do not disturb.
- Viber: chỉ đếm số tin chưa đọc theo tiêu đề cửa sổ Viber Desktop, không đọc được nội dung.
- App phải đang chạy (có thể thu nhỏ) thì mới có thông báo.

## Phần chạy ngoài (không nằm trong repo)
`sharepoint_bridge.py` (cổng 8765) và `print_bridge.py` (cổng 9173).

## Lưu ý bảo mật
Tài khoản và mật khẩu đang viết cứng trong `src/main.rs` và `src/dsp_asst.html`. Nên để repo ở chế độ private.
