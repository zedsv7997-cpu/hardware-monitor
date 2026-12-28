# Ô theo dõi phần cứng trên màn phụ

## Mục đích

Liếc sang màn phụ là biết CPU, RTX 5060, iGPU và RAM đang dùng bao nhiêu, nóng bao nhiêu, ăn bao nhiêu watt, cả khi chơi game lẫn khi làm việc.

## Giao diện

![Bên trái: lúc làm việc. Bên phải: lúc chơi game.](2026-12-24-hardware-widget.png)

- Hai mặt đồng hồ: CPU bên trái, RTX 5060 bên phải. Ở giữa là VRAM, RAM và iGPU.
- Vạch sáng quanh mặt là mức dùng, mỗi vạch 2%. Màu vạch là nhiệt độ: trắng (45 °C trở xuống), vàng nhạt (60), cam (72 đến 82), đỏ (92 trở lên), chuyển dần giữa các mốc.
- Số to ở giữa mặt là nhiệt độ, dưới nó là watt, dưới cùng là % mức dùng.
- Nhiệt độ, watt và % làm tròn đến số nguyên. VRAM và RAM hiện một số lẻ, ví dụ `6.9/8 GB`.
- Rộng 556, cao 212 px ở tỉ lệ 100%, tự phóng theo tỉ lệ của màn hình. Chữ Bahnschrift, có sẵn trong Windows.
- Phần nằm ngoài hình đồng hồ trong suốt và bấm chuột xuyên qua được.
- [Logo](../../../logo/logo.svg): con chip giữa mặt đồng hồ, dùng cho file .exe, taskbar và khay. Mỗi cỡ (16, 24, 32, 48, 64, 256) vẽ riêng cho khớp điểm ảnh.

## Cách hoạt động

- Luôn nằm trên các cửa sổ khác. Chỉ hiện trên taskbar và Alt+Tab lúc đang thu nhỏ, không cướp bàn phím lúc đang chơi game.
- Kéo bằng chuột trái để dời chỗ. Vị trí được ghi vào `%LOCALAPPDATA%\hardware-monitor-position.txt` để lần sau mở lại đúng chỗ, tính từ góc của màn đang chứa ô nên không lệch khi game đổi độ phân giải màn chính.
- Rê chuột vào ô thì hai nút hiện ra ở giữa, phía trên. Cả hai đều chỉ ẩn ô và ngừng đọc số: nút gạch ngang để lại biểu tượng trên taskbar, nút × để lại biểu tượng trong khay cạnh đồng hồ.
- Bấm biểu tượng, hoặc mở lại file .exe, thì ô về chỗ cũ với số mới, và bàn phím trả lại cho cửa sổ đang dùng. File .exe mở sau thay luôn bản đang chạy, để bản mới có hiệu lực ngay.
- Tắt hẳn: chuột phải vào ô hoặc vào biểu tượng trong khay, chọn "Thoát".
- Lần đầu mở, ô nằm ở góc dưới bên phải màn phụ. Khi màn phụ tắt hoặc rút ra, ô tạm sang màn chính, có lại màn phụ thì về chỗ cũ.
- Cập nhật mỗi giây. Số nào không đọc được thì hiện "–" và thử lại ở giây sau (ví dụ lúc đang cập nhật driver).

## Nguồn số liệu

| | Mức dùng | Nhiệt độ | Watt |
|---|---|---|---|
| CPU | Windows | cảm biến nhiệt của Windows, đi cùng số Tctl/Tdie của các phần mềm khác | đồng hồ điện của Windows (EMI): cả chip, gồm cả iGPU |
| RTX 5060, VRAM | driver NVIDIA (NVML) | NVML | NVML |
| iGPU 780M | driver AMD (ADL) | ADL | EMI: phần điện ngoài các nhân CPU, nhân với % iGPU đang chạy. Ghi `~` vì là ước lượng, lệch tối đa khoảng 3 W |
| RAM | Windows | không | không |

Đồng hồ điện của Windows được đọc ở một luồng riêng, vì thỉnh thoảng nó mất gần một giây mới trả lời: lúc đó số watt cũ được giữ lại, các số khác vẫn chạy và cửa sổ vẫn phản hồi. Các nguồn còn lại đều trả lời trong 1,5 ms. Tốn CPU nhất là driver AMD, khoảng ba phần tư, và nó không có cách hỏi nào rẻ hơn trên chip này.

Đã đọc thử mọi nguồn trên máy này, không cần quyền admin. Watt CPU là số "CPU package" mà các phần mềm khác hiện.

## Ràng buộc

- Một file .exe viết bằng Rust, không cần quyền admin, không cài thêm driver hay Visual C++. Đóng gói thành file zip chỉ chứa file đó.
- Cực nhẹ và số đúng là hai tiêu chí cao nhất: dưới 5 MB RAM, dưới 0,05% CPU, không chiếm VRAM.
- Chỉ viết cho máy này: chip AMD có iGPU và card NVIDIA. Máy luôn cắm sạc nên không xử lý chuyện tiết kiệm pin.

## Không làm

Nhiệt độ và watt của RAM, lớp phủ trong game, đồ thị lịch sử, cửa sổ cài đặt, tự chạy cùng Windows.

## Các cách đã cân nhắc

- **Kiểu:** thanh ghim mép trên không che cửa sổ nhưng mất 56 px chiều cao và không dời được. Ô nổi dời được, đổi lại che một góc cửa sổ. *Người dùng chọn ô nổi.*
- **Giao diện:** đồng hồ xe, ảnh nhiệt, kính mờ. *Người dùng chọn đồng hồ xe.*
- **Logo:** chip giữa mặt đồng hồ, đồng hồ kim, chữ H ghép bằng vạch sáng. *Người dùng chọn chip giữa mặt đồng hồ.*
- **Thu nhỏ:** co thành ô bé vẫn hiện số, hoặc ẩn xuống taskbar. *Người dùng chọn ẩn xuống taskbar.*
- **Nút ×:** cất vào khay cạnh đồng hồ như Zalo, Discord, hoặc ẩn xuống taskbar giống nút gạch ngang. *Người dùng chọn khay, vì × không được tắt hẳn chương trình.*
- **Số trên game, FPS và cửa sổ Cài đặt:** có trong bản 0.3.0 đến 0.4.0. *Người dùng bỏ ngày 2026-12-28, vì cửa sổ nằm đè không hiện được trong The Sims 4 ở Fullscreen, thử chèn DLL vào game cũng chưa hiện.*
- **Cách vẽ:** tự tính từng điểm ảnh bằng CPU, chữ nhờ GDI của Windows: cả chương trình dùng khoảng 1,2 MB RAM. Direct2D cho hình y hệt nhưng tốn thêm khoảng 5 MB và hơn chục luồng. egui và Tauri còn nặng hơn. *Tôi chọn cách đầu vì người dùng cần cực nhẹ.*

## Đạt khi

- Nhiệt độ, watt và VRAM của RTX khớp `nvidia-smi` đọc cùng lúc.
- Nhiệt độ CPU, watt CPU, % và nhiệt độ iGPU khớp HWiNFO đọc cùng lúc, trung bình lệch không quá 2 °C, 2 W và 2%.
- % CPU và RAM khớp số của Windows.
- Ô nằm đúng màn phụ, giống hình ở trên, không lấy mất bàn phím của cửa sổ đang dùng.
- Lúc ẩn, ở taskbar hay trong khay, không dùng CPU. Mở lại thì đúng chỗ, đúng cỡ, số mới.
- Đo thật sau một phút chạy: đạt các mức RAM, CPU, VRAM ở phần Ràng buộc.
