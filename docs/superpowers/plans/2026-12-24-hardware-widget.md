# Ô theo dõi phần cứng: kế hoạch code

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Một file .exe hiện ô "đồng hồ xe" trên màn phụ với mức dùng, nhiệt độ, watt của CPU, RTX 5060, iGPU, cùng VRAM và RAM.

**Architecture:** `sensors.rs` đọc số mỗi giây, `draw.rs` tự vẽ một `Reading` thành ảnh trong suốt bằng CPU, chữ dùng GDI, `place.rs` tính vị trí, `main.rs` giữ cửa sổ layered và nối ba phần lại. Tất cả chạy trên một luồng.

**Tech Stack:** Rust 2024, chỉ dùng `windows` 0.101. Gọi thẳng `nvml.dll` (NVIDIA) và `atiadlxx.dll` (AMD), đồng hồ điện EMI đọc thẳng thiết bị.

**Spec:** `docs/superpowers/specs/2026-12-24-hardware-widget-design.md`

## Global Constraints

- Không cần quyền admin, không cài driver, không thêm tính năng ngoài spec.
- Dưới 5 MB RAM, dưới 0,05% CPU, không chiếm VRAM.
- 556 × 212 px ở 100%, chữ Bahnschrift, màu và tọa độ theo mẫu "Đồng hồ xe" đã duyệt.
- Không commit cho tới khi người dùng yêu cầu.

## Review Focus

1. Màn phụ tắt rồi bật lại: ô sang màn chính, sau đó về chỗ cũ (Task 3).
2. File vị trí rỗng hoặc hỏng: coi như chưa lưu, không lỗi (Task 3).
3. Driver khởi động lại khi đang chạy: hiện "–" rồi tự có số lại (Task 1).
4. Watt các nhân lớn hơn watt cả chip do lệch thời điểm đo: iGPU hiện 0, không âm (Task 1).
5. Kéo ô sang màn chính tỉ lệ 200%: ô to gấp đôi, chữ vẫn nét (Task 4, kiểm bằng chạy thật).

---

### Task 1: Đọc cảm biến

**Files:** Create `Cargo.toml`, `.gitignore`, `src/main.rs` (tạm chỉ khai báo module), `src/sensors.rs` (kèm test)

**Produces:**
```rust
pub struct Part { pub usage: Option<f32>, pub temp: Option<f32>, pub watts: Option<f32> }
pub struct Memory { pub used: f32, pub total: f32 }            // GiB
pub struct Reading { pub cpu: Part, pub gpu: Part, pub igpu: Part, pub vram: Option<Memory>, pub ram: Option<Memory> }
impl Sensors { pub fn read(&mut self) -> Reading }              // Sensors::default(), gọi mỗi giây, lần đầu chỉ để lấy mốc
```

- [x] Test trước, chạy `cargo test` thấy fail:
```rust
assert_eq!(busy_percent((100, 1000), (150, 1200)), 75.0);      // (idle, total) trước và sau
assert_eq!(split_watts(16.0, 10.0, 0.0), (16.0, 0.0));         // cả chip, các nhân, % iGPU -> CPU, iGPU
assert_eq!(split_watts(50.0, 10.0, 100.0), (10.0, 40.0));
assert_eq!(split_watts(32.7, 33.4, 50.0), (32.7, 0.0));
// live_reading_is_complete: read(), chờ 1,1 s, read(): mọi trường là Some và trong khoảng hợp lý
// a_failed_source_is_reopened: nguồn đọc lỗi trả None, lần sau tự mở lại và có số
// an_opened_meter_shows_nothing_until_its_second_sample: đồng hồ điện vừa mở thì watt là None, lần đọc sau có số
```
- [x] Viết `sensors.rs`. CPU %: `GetSystemTimes`. RAM: `GlobalMemoryStatusEx`. RTX: `nvml.dll`, thiết bị 0. AMD: `ADL2_New_QueryPMLogData_Get` trên adapter đầu tiên trả về 0, cảm biến 19 (iGPU %), 28 (iGPU °C), 32 (CPU °C). Watt: `IOCTL_EMI_GET_MEASUREMENT` trên từng thiết bị đồng hồ điện, kênh có tên kết thúc `_PKG` và `_CORE`. Mở NVML xong thì trả phần RAM khởi tạo lại cho Windows. Nguồn nào đọc lỗi thì đóng, lần sau mở lại. Đồng hồ điện cần hai lần đọc mới ra watt, nên giây đầu sau khi mở lại hiện "–".
- [x] `cargo test` pass. So số in ra với `nvidia-smi` và bộ đếm Windows chạy cùng lúc.

### Task 2: Vẽ đồng hồ

**Files:** Create `src/draw.rs` (kèm test)

**Consumes:** `Reading`. **Produces:** `pub const WIDTH: i32 = 556; pub const HEIGHT: i32 = 212;` `pub fn paint(dpi: u32, r: &Reading, mouse: u32, show: impl FnOnce(HDC, SIZE) -> Result<()>) -> Result<()>` (`mouse` thêm ở Task 5)

- [x] Test trước:
```rust
assert_eq!(heat(20.0), 0xd7e8ee); assert_eq!(heat(60.0), 0xf4dda8); assert_eq!(heat(99.0), 0xe93a2e);
assert_eq!(heat(66.0), 0xf6c781);                              // giữa mốc 60 và 72
assert_eq!((lit(0.0), lit(50.0), lit(100.0)), (0, 26, 51));    // số vạch sáng trên 51 vạch
assert_eq!(whole(Some(80.6), "°"), "81°"); assert_eq!(whole(None, " W"), "–");
assert_eq!(gigabytes(Memory { used: 6.94, total: 7.96 }), "6.9/8 GB");
```
- [x] Viết `draw.rs` theo tọa độ của mẫu: tâm hai mặt (106,106) và (450,106), bán kính 105, 51 vạch từ 135° quét 270°, cột giữa x từ 215 đến 341.
- [x] `cargo test` pass.

### Task 3: Vị trí

**Files:** Create `src/place.rs` (kèm test)

**Produces:** `pub fn current() -> (i32, i32)`, `pub fn save(x: i32, y: i32)`. Bên trong: `struct Screen { full: RECT, work: RECT, primary: bool, dpi: u32 }`, `fn choose(saved: Option<(i32, i32)>, screens: &[Screen]) -> (i32, i32)`, `fn parse(text: &str) -> Option<(i32, i32)>`

- [x] Test trước, với màn chính 2560×1600 (200%) và màn phụ 1920×1080 tại x = 2560 (vùng làm việc cao 1032):
```rust
assert_eq!(choose(None, &both), (3900, 796));                  // góc dưới phải màn phụ, cách mép 24
assert_eq!(choose(Some((2600, 40)), &both), (2600, 40));
assert_eq!(choose(Some((2600, 40)), &main_only), (1400, 1032)); // màn chính, cỡ gấp đôi
assert_eq!((parse("2600 40"), parse(""), parse("abc 1")), (Some((2600, 40)), None, None));
```
- [x] Viết `place.rs`. Vị trí đã lưu chỉ dùng khi tâm ô nằm trong một màn đang có. `cargo test` pass.

### Task 4: Cửa sổ và chạy thật

**Files:** Modify `src/main.rs`

- [x] Cửa sổ `WS_POPUP` với `LAYERED | TOPMOST | TOOLWINDOW | NOACTIVATE`, `UpdateLayeredWindow` mỗi giây, hiện ra sau lần đọc đầu. Kéo bằng `HTCAPTION`, lưu vị trí khi thả, chuột phải có "Thoát", đặt lại vị trí khi `WM_DISPLAYCHANGE`, vẽ lại khi `WM_DPICHANGED`.
- [x] Chạy bản release, chụp vùng ô trên màn phụ, so với hình trong spec.
- [x] Kiểm: cửa sổ đang dùng không mất bàn phím, kéo và nhớ vị trí, file vị trí hỏng, menu "Thoát", kéo sang màn 200%.
- [x] Đo một phút: RAM riêng, thời gian CPU, VRAM của tiến trình. Đối chiếu Global Constraints.

### Task 5: Nút tắt và thu nhỏ

**Files:** Modify `src/draw.rs`, `src/main.rs`

**Produces:** `pub fn hit(x: f32, y: f32) -> u32` (`HTMINBUTTON`, `HTCLOSE` hoặc `HTCAPTION`), `pub fn icon() -> Result<HICON>`

- [x] Test trước: `hit` tìm đúng nút, phần còn lại để kéo; nút chỉ hiện khi `mouse != HTNOWHERE`; nền nút không che chữ VRAM; biểu tượng có nền trong suốt.
- [x] `WM_NCMOUSEMOVE` và `WM_NCMOUSELEAVE` bật, tắt hai nút. Thu nhỏ: dừng đồng hồ hẹn giờ, đổi kiểu cửa sổ sang `APPWINDOW` lúc đang ẩn, rồi `SW_SHOWMINNOACTIVE`. Mở lại bắt ở `WM_SIZE`, lấy mốc mới cho các số trung bình, 200 ms sau hiện ô.
- [x] Kiểm trên cửa sổ thật: có biểu tượng trên taskbar khi ẩn, 0 chu kỳ CPU khi ẩn, mở lại đúng chỗ và trả bàn phím.

### Task 6: Tối ưu

- [x] Vẽ theo đoạn: cách viền 10 điểm ảnh thì 9 điểm kế tiếp cũng không chạm viền. Ảnh phải trùng từng byte với bản cũ ở mọi tỉ lệ.
- [x] Bỏ `nvml-wrapper`, gọi thẳng 7 hàm của `nvml.dll`. Số phải trùng với bản cũ khi đọc cùng lúc.
- [x] Bản release: `lto`, một codegen unit, `panic = "abort"`.

### Task 7: Nút × cất ô vào khay

**Files:** Modify `src/main.rs`, `Cargo.toml` (`Win32_UI_Shell`)

- [x] `Shell_NotifyIconW`: thêm biểu tượng khi bấm ×, gỡ khi ô hiện lại hoặc khi thoát. Bấm trái mở lại, bấm phải ra menu "Thoát".
- [x] Taskbar khởi động lại (`TaskbarCreated`) lúc ô đang nằm trong khay: thêm lại biểu tượng, nếu không sẽ không còn cách mở ô.
- [x] Mở lại file .exe khi chương trình còn chạy: gọi ô đang có ra, không sinh ô thứ hai.
- [x] Kiểm trên cửa sổ thật: × không thoát chương trình, 0 chu kỳ CPU khi ẩn, mở lại đúng chỗ, menu mở lại nhiều lần không tự tắt, cất ra vào 20 lần không tăng bộ nhớ, thoát không để lại biểu tượng.

### Task 8: Đóng gói

**Files:** Create `.cargo/config.toml`, Modify `.gitignore` (`/dist`)

- [x] Gộp Visual C++ runtime vào file .exe, vì Windows không có sẵn `VCRUNTIME140.dll`. Thư viện C thì Windows có sẵn nên để ngoài cho nhẹ.
- [x] Build rồi nén. `--remap-path-prefix` bỏ tên tài khoản Windows khỏi các đường dẫn nằm trong file .exe:

```powershell
cargo build --release --locked --config "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE\.cargo=cargo']"
New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive target\release\hardware-monitor.exe dist\hardware-monitor-0.1.0.zip -Force
```

- [x] Kiểm trên bản giải nén từ zip, trong thư mục trống: chỉ cần DLL có sẵn trong Windows, không chứa tên tài khoản, mở đúng góc màn phụ và lưu được vị trí.

### Task 9: Logo

**Files:** Create `logo/logo.svg`, `logo/logo.ico`, `logo/logo.rc`, `logo/logo.res`, `build.rs`; Modify `src/draw.rs`, `src/main.rs`

- [x] Test `the_exe_holds_the_logo_in_every_size`: nạp logo từ chính file .exe ở từng cỡ, kiểm góc trong suốt và con chip ở giữa.
- [x] `build.rs` đưa `logo.res` cho trình liên kết. Đổi hình thì thay `logo.ico` rồi chạy `rc -fo logo.res logo.rc` trong thư mục `logo` (`rc.exe` có trong Windows SDK).
- [x] Taskbar và khay dùng logo này. Bỏ hàm vẽ icon lúc chạy.
- [x] Đóng gói lại như Task 8.
