# WorkHub Sun PhuQuoc v11 (.exe)

## Đã sửa triệt để lỗi Popup không hiện!
- **Nguyên nhân gốc ở các bản trước:** popup `toast_wv` được tạo dạng *cửa sổ con* **trước** các tab WebView (Teams/Outlook/DSP/Viber), nên khi mở tab mới các tab đó **che đè lên popup** làm bạn không thấy popup hiện ra dù có thông báo!
- **Bản v11:** đổi popup sang **1 cửa sổ nổi riêng (`always_on_top`, không viền)** ở góc dưới phải màn hình — luôn nổi lên trên cùng kể cả trên Outlook, Teams, DSP ASST hay Viber Desktop.
- **Tăng cường bắt tin nhắn Teams v2 & Outlook Mail:** ngoài `window.Notification`, `ServiceWorker` và tiêu đề tab, giờ app quét trực tiếp **dòng chat chưa đọc đầu tiên (`chat-list-item`)** của Teams v2 và **email đầu tiên (`[role="option"]`)** của Outlook mỗi 2.5 giây.

## Cách build
Giải nén `workhub-sunpq-v11.zip`, tải đè lên repo `dispatchpqc` (giữ đúng `.github/workflows/build.yml`, `build.rs`, `src/app.ico`), vào **Actions → Build WorkHub Sun PhuQuoc v11 (.exe) → Run workflow** để tải **`workhub-sunpq-v11-exe`**.
