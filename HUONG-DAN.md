# WorkHub Sun PhuQuoc v9 (.exe)

## Điểm mới ở bản v9
- **Bắt trực tiếp thông báo của Microsoft Teams v2 & Outlook Mail** (`window.Notification` + `ServiceWorkerRegistration.showNotification`):
  - Hiện **popup ngay trong WorkHub** kèm tên người gửi + nội dung tin nhắn + **chuông báo nhẹ** + cộng số đỏ trên thanh menu.
  - Bấm vào popup nhảy thẳng tới đúng tab **Teams** hoặc **Outlook Mail**.
- Giữ nguyên icon `workhub.exe` chính hãng **Sun PhuQuoc Airways** (`src/app.ico` + `build.rs`).

## Lưu ý về Viber Desktop
Viber dùng hệ thống popup Qt riêng chứ không đăng ký trong *Windows Settings → Notifications*. Hãy mở **Viber → Cài đặt → Thông báo** và bật hiển thị popup + âm thanh ngay trong Viber.

## Cách build
Giải nén `workhub-sunpq-v9.zip`, tải đè lên repo `dispatchpqc` (giữ đúng `.github/workflows/build.yml`, `build.rs`, `src/app.ico`), vào **Actions → Build WorkHub Sun PhuQuoc v9 (.exe) → Run workflow** để tải **`workhub-sunpq-v9-exe`**.
