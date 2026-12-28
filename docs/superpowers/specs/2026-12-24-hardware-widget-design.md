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
- Rê chuột vào ô thì hai nút hiện ra ở giữa, phía trên. Cả hai đều chỉ ẩn ô, và ngừng đọc số nếu lớp phủ cũng đang tắt: nút gạch ngang để lại biểu tượng trên taskbar, nút × để lại biểu tượng trong khay cạnh đồng hồ.
- Bấm biểu tượng, hoặc mở lại file .exe, thì ô về chỗ cũ với số mới, và bàn phím trả lại cho cửa sổ đang dùng.
- Tắt hẳn: chuột phải vào ô hoặc vào biểu tượng trong khay, chọn "Thoát".
- Lần đầu mở, ô nằm ở góc dưới bên phải màn phụ. Khi màn phụ tắt hoặc rút ra, ô tạm sang màn chính, có lại màn phụ thì về chỗ cũ.
- Cập nhật mỗi giây. Số nào không đọc được thì hiện "–" và thử lại ở giây sau (ví dụ lúc đang cập nhật driver).

## Lớp phủ trên app và game

- Chữ viền tối, nền trong suốt, ở góc trên bên trái màn chính. Mỗi nhóm một dòng, các số thẳng cột. Dòng hay cột nào tắt hết thì không chiếm chỗ.
- 22 thông số, dấu * là bật sẵn. CPU: nhiệt độ*, mức dùng*, watt*, xung, lõi bận nhất. GPU: nhiệt độ*, mức dùng*, watt*, xung nhân, VRAM đã dùng*, mức dùng bus VRAM, xung VRAM. iGPU: nhiệt độ*, mức dùng*, watt*, xung, VRAM đã dùng*. RAM: đã dùng*, commit. FPS: FPS*, frametime*, 1% low.
- Bật, tắt trong cửa sổ Cài đặt, mở được cả khi ô đang ẩn. Không có phím tắt.
- Cửa sổ Cài đặt mở từ nút bánh răng luôn hiện trên ô, hoặc menu chuột phải: nút bật tắt lớp phủ, cỡ chữ theo pixel màn hình (10 đến 49, mặc định 27), nút bật tắt và màu riêng cho từng thông số. Bên trái là 5 nhóm, mỗi nhóm có nút tắt cả nhóm mà vẫn nhớ các thông số bên trong; bên phải chỉ có tên (tối đa 16 chữ, chỉ hiện ở lớp phủ) và các thông số của nhóm đang chọn. Bảng màu chỉ mở ra khi bấm chấm màu ở cuối dòng, thông số đang tắt thì không có chấm; "Đổi màu cả nhóm" đổi màu cả tên và các số trong nhóm. Màu tự động: nhiệt độ theo độ nóng như ở ô, còn lại màu trắng.
- Tất cả được ghi vào `%LOCALAPPDATA%\hardware-monitor-overlay.txt`, mỗi thông số một dòng.
- Chuột bấm xuyên qua. Có cửa sổ nào chen lên trên thì trong vòng 1 giây tự lên lại, vì có game cũng tự đặt mình lên trên cùng.
- FPS và frametime là của chương trình đang ở phía trước, trung bình trong giây vừa rồi. 1% low là trung bình của 1% khung hình chậm nhất trong 30 giây gần nhất, cần ít nhất 100 khung hình. Chương trình không vẽ khung hình nào thì hiện "–".
- Đè lên game thì Windows chuyển game từ overlay plane sang ghép hình bằng DWM, với mọi kiểu cửa sổ, kể cả DirectComposition. Đo bằng chương trình giả game ở 2560×1600 khi GPU chạy hết sức: mất 4 đến 12% FPS, vsync không còn giữ FPS, nhưng không có khung hình nào bị khựng. Ô ở màn phụ không gây ra chuyện này.
- Hiện trên cửa sổ thường và Borderless. Chế độ Fullscreen độc quyền (cả kiểu cũ lẫn flip model) che mất nó.

## Nguồn số liệu

| | Mức dùng | Nhiệt độ | Watt |
|---|---|---|---|
| CPU | Windows | cảm biến nhiệt của Windows, đi cùng số Tctl/Tdie của các phần mềm khác | đồng hồ điện của Windows (EMI): cả chip, gồm cả iGPU |
| RTX 5060, VRAM | driver NVIDIA (NVML) | NVML | NVML |
| iGPU 780M | driver AMD (ADL) | ADL | EMI: phần điện ngoài các nhân CPU, nhân với % iGPU đang chạy. Ghi `~` vì là ước lượng, lệch tối đa khoảng 3 W |
| RAM | Windows | không | không |

Xung CPU: bộ đếm "Actual Frequency" của Windows, cùng số với Task Manager. Lõi bận nhất và commit: Windows. Xung GPU, xung và mức dùng bus VRAM: NVML. Xung iGPU: ADL. VRAM của iGPU (phần RAM dành riêng cho nó): nhân đồ họa của Windows (D3DKMT), khớp số "Dedicated" của Windows; ADL cũng có số này nhưng lần đầu mất 0,2 giây CPU và 3 MB. Quạt và nhiệt độ VRAM thì driver trên máy này không cho đọc.

Cảm biến được đọc ở một luồng riêng để cửa sổ luôn phản hồi ngay. Đồng hồ điện của Windows lại có luồng của nó, vì thỉnh thoảng nó mất gần một giây mới trả lời: lúc đó số watt cũ được giữ lại, các số khác vẫn chạy.

FPS: sự kiện Present::Info (184) của DxgKrnl qua ETW, mỗi khung hình đúng một sự kiện, đã đếm khớp với D3D11 trên cả hai card và OpenGL. Không chèn gì vào game. Windows chỉ cho nhóm "Performance Log Users" và admin nghe, nên app yêu cầu quyền admin mỗi lần mở (người dùng chọn cách này).

Đã đọc thử mọi nguồn trên máy này. Trừ FPS, không nguồn nào cần quyền admin. Watt CPU là số "CPU package" mà các phần mềm khác hiện.

## Ràng buộc

- Một file .exe viết bằng Rust, chạy bằng quyền admin, không cài thêm driver hay Visual C++. Đóng gói thành file zip chỉ chứa file đó.
- Cực nhẹ và số đúng là hai tiêu chí cao nhất: dưới 5 MB RAM, dưới 0,05% CPU, không chiếm VRAM.
- Chỉ viết cho máy này: chip AMD có iGPU và card NVIDIA. Máy luôn cắm sạc nên không xử lý chuyện tiết kiệm pin.

## Không làm

Nhiệt độ và watt của RAM, đồ thị lịch sử, tự chạy cùng Windows.

## Các cách đã cân nhắc

- **Kiểu:** thanh ghim mép trên không che cửa sổ nhưng mất 56 px chiều cao và không dời được. Ô nổi dời được, đổi lại che một góc cửa sổ. *Người dùng chọn ô nổi.*
- **Giao diện:** đồng hồ xe, ảnh nhiệt, kính mờ. *Người dùng chọn đồng hồ xe.*
- **Logo:** chip giữa mặt đồng hồ, đồng hồ kim, chữ H ghép bằng vạch sáng. *Người dùng chọn chip giữa mặt đồng hồ.*
- **Thu nhỏ:** co thành ô bé vẫn hiện số, hoặc ẩn xuống taskbar. *Người dùng chọn ẩn xuống taskbar.*
- **Nút ×:** cất vào khay cạnh đồng hồ như Zalo, Discord, hoặc ẩn xuống taskbar giống nút gạch ngang. *Người dùng chọn khay, vì × không được tắt hẳn chương trình.*
- **Lớp phủ:** cột chữ góc trên trái, góc trên phải, hoặc một hàng ngang. *Người dùng chọn góc trên trái. Lúc đầu có phím tắt Ctrl+Alt+O, sau đó người dùng bỏ, chỉ bật tắt trong Cài đặt.*
- **Màu lớp phủ:** một màu chung, hoặc mỗi thông số một màu như MSI Afterburner. *Người dùng chọn mỗi thông số một màu.*
- **Cửa sổ Cài đặt:** mọi thông số cùng lúc trong hai cột, từng nhóm một, hoặc mỗi nhóm một hàng nút chữ. *Kiểu đầu người dùng thấy rối mắt, rồi chọn từng nhóm một.*
- **Cách đưa số lên game:** cửa sổ trong suốt, hoặc chèn DLL vào game như RivaTuner. Chèn DLL thì hiện được cả ở Fullscreen độc quyền, nhưng dễ bị anti-cheat chặn. *Tôi chọn cửa sổ trong suốt.*
- **Cách vẽ:** tự tính từng điểm ảnh bằng CPU, chữ nhờ GDI của Windows: cả chương trình dùng khoảng 1,2 MB RAM. Direct2D cho hình y hệt nhưng tốn thêm khoảng 5 MB và hơn chục luồng. egui và Tauri còn nặng hơn. *Tôi chọn cách đầu vì người dùng cần cực nhẹ.*

## Đạt khi

- Nhiệt độ, watt và VRAM của RTX khớp `nvidia-smi` đọc cùng lúc.
- Nhiệt độ CPU, watt CPU, % và nhiệt độ iGPU khớp HWiNFO đọc cùng lúc, trung bình lệch không quá 2 °C, 2 W và 2%.
- % CPU và RAM khớp số của Windows.
- Ô nằm đúng màn phụ, giống hình ở trên, không lấy mất bàn phím của cửa sổ đang dùng.
- FPS trên lớp phủ khớp số khung hình game tự đếm, lệch không quá 1%.
- Lúc ẩn, ở taskbar hay trong khay, và lớp phủ tắt, không dùng CPU. Mở lại thì đúng chỗ, đúng cỡ, số mới.
- Đo thật sau một phút chạy: đạt các mức RAM, CPU, VRAM ở phần Ràng buộc.
