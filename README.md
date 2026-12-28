# Hardware Monitor

Ô nhỏ trên màn phụ, hiện mức dùng, nhiệt độ và watt của CPU, card NVIDIA, iGPU AMD và RAM. Bật thêm được các số đó cùng FPS và frametime ngay trên app hay game.

## Cài

1. Tải [hardware-monitor.zip](https://github.com/zedsv7997-cpu/hardware-monitor/raw/main/hardware-monitor.zip) (bản 0.4.0).
2. Giải nén, mở `hardware-monitor.exe`. Windows hỏi quyền admin thì bấm **Yes**: app cần quyền đó để đọc FPS. Không cần cài thêm gì.

Nếu Windows báo "Windows protected your PC": bấm **More info**, rồi **Run anyway**. File chưa có chữ ký số nên Windows hỏi.

## Hiện số trên app và game

Bấm bánh răng trên ô, rồi bật nút "Hiện số trên game". Số nằm ở góc trên bên trái màn chính, chuột bấm xuyên qua được. Khi ô đang ẩn thì chuột phải vào biểu tượng cạnh đồng hồ, chọn "Cài đặt…".

Cũng trong cửa sổ đó, bên trái chọn nhóm, bên phải là các thông số của nhóm:

- Cỡ chữ từ 10 đến 49 px.
- Nút trước tên nhóm tắt cả nhóm, ví dụ để ẩn iGPU.
- 22 thông số của CPU, GPU, iGPU, RAM và FPS, mỗi cái có nút bật tắt riêng. VRAM nằm trong GPU và iGPU.
- Tên: chọn nhóm rồi gõ ở ô "Tên", ví dụ "RTX 5060". Xóa trống thì về tên gốc.
- Màu: bấm chấm màu ở cuối dòng để mở bảng màu, bấm lần nữa để đóng. Chấm cạnh ô "Tên" là màu của tên; bật "Đổi màu cả nhóm" thì mọi số trong nhóm đổi theo. Ô "A" trả về màu tự động; nhiệt độ khi đó tự đổi màu theo độ nóng.

Lưu ý:

- Trong game, chọn chế độ **Borderless** (Windowed Fullscreen). Chế độ Fullscreen độc quyền che mất số.
- Khi có cửa sổ nào nằm đè lên game, Windows phải ghép hình cho cả màn, nên game nặng có thể mất vài % FPS, và vsync có thể không còn giữ FPS. Cần FPS tối đa thì tắt lớp số trong Cài đặt và nhìn ô ở màn phụ, ô đó không ảnh hưởng.

## Tắt hẳn

Chuột phải vào ô, chọn "Thoát".
