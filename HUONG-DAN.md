# WorkHub Sun PhuQuoc v4 (.exe)

## Đã sửa toàn bộ lỗi ở bản v3
- **Bỏ hoàn toàn màn hình đăng nhập nội bộ của `index (44).html`**: đăng nhập WorkHub AIO 1 lần (`admin / admin` hoặc `admin1 / admin1`) là vào thẳng **DSP ASST** với đầy đủ **Lọc chuyến bay**, **In tài liệu**, **In OFP**, **Check PIB / MET**.
- **Chạy qua HTTP nội bộ (`127.0.0.1`) thay vì `with_html()`**: khắc phục triệt để lỗi mất `localStorage`/`sessionStorage` (76 lệnh lưu trữ trong `index (44).html`) và giúp **YouTube Player** + **Windy** tải nhanh, không lag.
- **Sửa lỗi viền đen / khung trắng lệch và lag khi kéo cửa sổ**: tính toạ độ theo **Physical Pixel DPI**, chỉ resize tab đang mở (không resize các tab ẩn) và gắn User-Agent Edge chuẩn cho **Microsoft Teams / Outlook / SharePoint**.
- **Thêm tab Flightradar24**: mở trực tiếp radar khu vực Phú Quốc (`VVPQ / PQC`) trong tab gốc để không bị chặn `X-Frame-Options`.

## Cách build lại trên GitHub Actions
1. Giải nén `workhub-sunpq-v4.zip` và tải đè lên repo `dispatchpqc` (nhớ giữ đúng đường dẫn `.github/workflows/build.yml`).
2. Vào **Actions → Build WorkHub Sun PhuQuoc v4 (.exe) → Run workflow**.
3. Tải artifact **`workhub-sunpq-v4-exe`**, giải nén lấy `workhub.exe`.
