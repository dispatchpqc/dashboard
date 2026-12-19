# WorkHub Sun PhuQuoc v7 (.exe)

## Điểm mới ở bản v7
- **Nhúng trực tiếp cửa sổ Viber Desktop (`Viber.exe`) vào bên trong WorkHub** bằng Windows API (`SetParent` + `MoveWindow`), không cần cài thêm crate Rust mới:
  - Khi bấm vào mục **Viber Desktop**, app sẽ tự tìm cửa sổ Viber đang chạy và gắn thẳng vào khung bên phải, tự đổi kích thước theo cửa sổ & khi thu gọn menu.
  - Nếu Viber chưa mở, app hiện nút **Mở Viber Desktop** và **Nhúng cửa sổ Viber ngay**.
  - Khi tắt WorkHub, cửa sổ Viber tự động tách trả về màn hình desktop bình thường (không bị tắt theo).
  - Theo dõi tiêu đề Viber để hiện số báo đỏ & popup khi có tin nhắn mới.

## Cách build
Giải nén `workhub-sunpq-v7.zip`, tải đè lên repo `dispatchpqc` (giữ đúng `.github/workflows/build.yml`), vào **Actions → Build WorkHub Sun PhuQuoc v7 (.exe) → Run workflow** để tải **`workhub-sunpq-v7-exe`**.
