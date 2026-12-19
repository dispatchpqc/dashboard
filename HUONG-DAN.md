# WorkHub Sun PhuQuoc v5 (.exe)

## Điểm mới ở bản v5
- **Bỏ menu trùng lặp của `index (44).html`**: đã ẩn hoàn toàn sidebar nội bộ của DSP ASST và đưa 4 mục (**Lọc chuyến bay**, **Check Route / In**, **In OFP**, **Check PIB / MET**) thẳng lên thanh menu chính của app — giao diện gọn gàng, full 100% chiều ngang.
- **Nút thu gọn thanh menu (`‹` / `›`)**: thu từ `236px` về `64px` (chỉ hiện icon + chấm/số báo chưa đọc) để tăng không gian làm việc.
- **Badge số tin nhắn / mail mới + Popup thông báo bấm để mở ngay**: tự động theo dõi tiêu đề của **Outlook Mail**, **Microsoft Teams** và **Viber Web**; khi có mail/tin nhắn mới ở tab nền sẽ hiện số đỏ trên menu và bật popup góc dưới phải — bấm vào popup nhảy thẳng tới đúng mục đó.
- **YouTube trực tiếp như web (`https://www.youtube.com`)**: duyệt, tìm kiếm, đăng nhập và xem trực tiếp không còn bị giới hạn khung embed.
- **Tối ưu hiệu năng tránh lag**: chỉ tải tab khi bấm vào lần đầu (lazy load), chỉ resize tab đang mở, giảm hiệu ứng CSS nặng và chạy HTTP nội bộ `127.0.0.1` siêu nhẹ.

## Cách build lại
1. Giải nén `workhub-sunpq-v5.zip` và tải đè lên repo `dispatchpqc` (đảm bảo giữ đúng đường dẫn `.github/workflows/build.yml`).
2. Vào **Actions → Build WorkHub Sun PhuQuoc v5 (.exe) → Run workflow**.
3. Tải artifact **`workhub-sunpq-v5-exe`**, giải nén lấy `workhub.exe`.
