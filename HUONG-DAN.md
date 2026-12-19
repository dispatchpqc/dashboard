# WorkHub v2 — Ứng dụng Desktop thật (Rust + WebView2)

Bản **v2** đã nâng cấp thành ứng dụng All-in-One thật sự (giống Ferdium / Shift / Rambox):
- **Giữ nền từng tab (0ms chuyển tab):** Mỗi app (Outlook Mail, Microsoft Teams, Lịch, Zalo Web, Gmail...) chạy trong một WebView2 riêng. Khi chuyển qua lại không bao giờ bị tải lại trang, không mất email đang soạn hay tin nhắn đang đọc. (Dấu chấm xanh bên cạnh tên app = đang giữ nền sẵn.)
- **Lưu đăng nhập vĩnh viễn:** Toàn bộ cookie và phiên đăng nhập lưu tại `%LOCALAPPDATA%\WorkHub\webview_profile`.
- **Tự thêm / xóa web ngay trên thanh bên:** Bấm nút **`+`** để thêm Jira, Notion, Slack, SharePoint... Danh sách tự lưu vào `%LOCALAPPDATA%\WorkHub\apps.json`.

## Cách tải file `workhub.exe` (Không cần quyền Admin trên máy công ty)
1. Tạo 1 repository mới (Private hoặc Public) trên [github.com](https://github.com).
2. Tải toàn bộ thư mục này lên repo đó (nhớ có đủ **`.github/workflows/build.yml`**, `Cargo.toml`, `src/`).
3. Mở tab **Actions** trên GitHub → chọn **Build WorkHub v2 (.exe)** → nhấn **Run workflow**.
4. Chờ 2–4 phút cho đến khi hiện tick xanh → tải **`workhub-v2-windows-exe`** ở mục **Artifacts**, giải nén là có **`workhub.exe`** dùng ngay!
