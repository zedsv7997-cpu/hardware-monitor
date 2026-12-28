# Hardware Monitor

Ô nhỏ trên màn phụ, hiện mức dùng, nhiệt độ và watt của CPU, card NVIDIA, iGPU AMD và RAM. Bật thêm được các số đó cùng FPS và frametime ngay trên app hay game.

## Cài

1. Tải [hardware-monitor.zip](https://github.com/zedsv7997-cpu/hardware-monitor/raw/main/hardware-monitor.zip) (bản 0.3.1).
2. Giải nén, mở `hardware-monitor.exe`. Windows hỏi quyền admin thì bấm **Yes**: app cần quyền đó để đọc FPS. Không cần cài thêm gì.

Nếu Windows báo "Windows protected your PC": bấm **More info**, rồi **Run anyway**. File chưa có chữ ký số nên Windows hỏi.

## Hiện số trên app và game

Chuột phải vào ô (hoặc biểu tượng cạnh đồng hồ), chọn "Cài đặt…", rồi bật nút "Hiện số trên app và game". Số nằm ở góc trên bên trái màn chính, chuột bấm xuyên qua được.

Cũng trong cửa sổ đó:

- Cỡ chữ từ 10 đến 49 px.
- 21 thông số của CPU, GPU, VRAM, iGPU, RAM và FPS, mỗi cái có nút bật tắt riêng.
- Màu: bấm vào tên một thông số, hoặc tên nhóm để đổi cả nhóm, rồi chọn màu ở hàng dưới cùng. Ô "A" trả về màu tự động; nhiệt độ khi đó tự đổi màu theo độ nóng.

Lưu ý:

- Trong game, chọn chế độ **Borderless** (Windowed Fullscreen). Chế độ Fullscreen độc quyền che mất số.
- Khi có cửa sổ nào nằm đè lên game, Windows phải ghép hình cho cả màn, nên game nặng có thể mất vài % FPS, và vsync có thể không còn giữ FPS. Cần FPS tối đa thì tắt lớp số trong Cài đặt và nhìn ô ở màn phụ, ô đó không ảnh hưởng.

## Tắt hẳn

Chuột phải vào ô, chọn "Thoát".
