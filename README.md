# WorkHub · Sun PhuQuoc Airways

Ứng dụng Windows (Rust + Slint + WebView2) cho điều phối bay.

## Tạo file exe
1. Upload toàn bộ nội dung thư mục này lên repo (gồm cả `.github`, `.cargo`, `Cargo.lock`), nhánh `main`.
2. Tab **Actions** → workflow **Build WorkHub** → chờ chạy xong.
3. Tải artifact `WorkHub-SunPQ` → giải nén được `workhub.exe`.

Máy chạy cần WebView2 Runtime (có sẵn trên Windows 11 và phần lớn Windows 10) và `curl.exe` (có sẵn từ Windows 10).

## Bảng Lọc chuyến bay
- **Trạng thái**: lấy tín hiệu ADS-B từ [adsb.lol](https://adsb.lol) (dữ liệu ODbL) theo số đăng ký tàu, dùng callsign SPQ + số hiệu nếu thiếu REG.
  App tra toàn bộ CREWLIST theo REG và STD, kể cả chặng ngoài bộ lọc. Chặng liền trước phải đến đúng DEP, không trùng giờ hoặc chồng lịch, thời gian nối chuyến tối đa 18 giờ. Rê chuột lên «Chờ tàu từ…» để xem chuỗi chặng. Nếu thiếu ADS-B, vị trí theo STD/STA có nhãn «theo lịch». Tàu đã đến sân bay đi không có nghĩa là chuyến sắp bay đã hoàn thành.
  WorkHub tra vị trí theo REG từ 3 giờ trước STD của chặng trước hoặc từ 12 giờ trước STD nếu có REG nhưng thiếu chặng nối. Bấm «Chờ tàu từ…» để xem chặng đưa tàu về trên Flightradar24. Nếu có tín hiệu chuyến khác mà thiếu hành trình, app chỉ hiện số hiệu đang bay. «Đã ở DEP» cần tín hiệu mặt đất trong 5 km quanh tọa độ [OurAirports](https://ourairports.com/data/) và vị trí không quá 150 giây tuổi. Đây là thông tin tham khảo, không xác nhận tàu đã vào bãi hoặc sẵn sàng khai thác.
  «Chờ tàu về» cho biết tàu đang ở ngoài vùng sân bay đi, chưa xác nhận hướng bay. «Chờ tàu đáp» cho biết tàu ở gần sân, đang bay với số hiệu khác. Thiếu tín hiệu trước STD sẽ hiện «Chưa rõ vị trí». Bộ lọc Chờ tàu gom hai trạng thái chờ.
  Nhãn «theo lịch» nghĩa là không có tín hiệu, app ước tính theo STD/STA trong crewlist, **không phải xác nhận tàu đã đáp**.
  Bấm vào trạng thái để mở Flightradar24.
- **OFP / GD**: bấm «Kiểm tra OFP & GD» (cần SharePoint Bridge cổng 8765).

### Làm mới trạng thái
Khi bảng hiển thị, WorkHub tính lại nhãn mỗi 20 giây và kiểm tra hàng đợi mỗi 30 giây. Mỗi tàu thường được tra sau tối thiểu 2 phút, hoặc 15 phút cho chuyến chưa có chặng nối và còn hơn 3 giờ tới STD. Lỗi dịch vụ sẽ tạm dừng truy vấn 5 phút. Giờ trên thanh công cụ là lần tra gần nhất của bảng. Rê chuột lên từng trạng thái để xem giờ tra riêng.

### Nạp từ Outlook
Trong Outlook của WorkHub, bấm tải tệp có tên chứa CREWLIST, CREW LIST hoặc CREW_LIST (XLSX, XLS, CSV, tối đa 4 MB). WorkHub lưu bản tải xuống, kiểm tra trang tính đầu tiên và nạp vào Lọc chuyến bay. Bấm thông báo để mở bảng. Không cần cấp quyền quét hộp thư. Tải từ trình duyệt ngoài vẫn cần chọn tệp thủ công. Chỉ tải từ người gửi tin cậy và kiểm tra đúng ngày, phiên bản trước khi dùng.

### DATE, STD và STA
Nếu có hai bộ Local và Zulu, WorkHub bỏ các cột Zulu khỏi dữ liệu nạp, giữ nguyên file gốc và hiện số cột đã bỏ. Với STD và STA trùng tên, app nhận diện giờ Local riêng cho từng cặp qua nhãn hoặc chênh lệch giờ trên các chặng phía đông UTC, kể cả khi qua nửa đêm. Nếu có đúng hai DATE, luôn giữ DATE đầu và bỏ DATE sau, bất kể thứ tự hai bộ giờ. Nếu chỉ có một DATE thì giữ nguyên. Khi chỉ có một DATE không nhãn đi cùng hai bộ giờ, app hiểu DATE là ngày Local. File một bộ giờ không nhãn vẫn dùng quy ước UTC cũ. Bảng lọc, ảnh chụp và Excel xuất dùng giờ Local đã chọn. WorkHub tính thời điểm UTC nội bộ để theo dõi chuyến và nối chặng.

## Lịch trực và đăng ký nghỉ
Giao diện ở src/schedule được đóng gói trong WorkHub. Mở Lịch trực → Đăng ký off để chọn tháng và tên. Đăng ký trực tiếp dùng Google Apps Script trong config.js. Admin cần nhập token GitHub để lưu lịch.

Giữ kho dispatchpqc/crewlist-dsp-asst cùng dữ liệu và cấu hình truy cập. Lịch và chỉ báo ca vẫn đọc dữ liệu từ kho này. WorkHub không cần GitHub Pages. Trước khi tắt Pages, hãy chuyển người dùng các liên kết đăng ký cũ sang app. Không xóa kho dữ liệu.

## Nghiệp vụ trong app
Lọc chuyến bay, kiểm tra đường bay, in OFP/GD và kiểm tra PIB/MET chạy trong WebView2 cục bộ. Các thư viện trong src/vendor gồm SheetJS 0.20.3, PDF.js 3.11.174, pdf-lib 1.17.1, html2canvas 1.4.1, Tesseract.js và core 5.1.1, dữ liệu eng 4.0.0_best_int và Leaflet 1.9.4. Giữ thư mục này khi build, kèm giấy phép trong src/vendor/licenses khi phân phối.

Dữ liệu trực tuyến, bản đồ, SharePoint và dịch vụ in vẫn cần kết nối tương ứng. Kiểm tra với tệp nghiệp vụ và máy in thử trước khi chuyển ca sang bản mới.

## Thông báo mail / Teams / Viber
- Outlook và Teams được mở ẩn sau khi đăng nhập app. Cần đăng nhập mỗi tab một lần và bật thông báo trên màn hình trong cài đặt của Outlook/Teams.
- Popup hiện ở góc phải dưới qua biểu tượng khay. Nếu không thấy, kiểm tra Windows Settings → Notifications và chế độ Do not disturb.
- Viber: chỉ đếm số tin chưa đọc theo tiêu đề cửa sổ Viber Desktop, không đọc được nội dung.
- App phải đang chạy (có thể thu nhỏ) thì mới có thông báo.

## Phần chạy ngoài (không nằm trong repo)
`sharepoint_bridge.py` (cổng 8765) và `print_bridge.py` (cổng 9173).

## Lưu ý bảo mật
Tài khoản và mật khẩu đang viết cứng trong `src/main.rs` và `src/dsp_asst.html`. Nên để repo ở chế độ private.
