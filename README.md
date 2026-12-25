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

## Phần chạy ngoài (không nằm trong repo)
`sharepoint_bridge.py` (cổng 8765) và `print_bridge.py` (cổng 9173).

## Lưu ý bảo mật
Tài khoản và mật khẩu đang viết cứng trong `src/main.rs` và `src/dsp_asst.html`. Nên để repo ở chế độ private.
