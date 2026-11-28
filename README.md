# Checkshot

**Phần mềm kiểm tra số lần chụp (shutter count) của máy ảnh từ file RAW/JPEG.**
Viết bằng Rust, giao diện tiếng Việt, kéo & thả file để kiểm tra. Chạy trên Windows, macOS và Linux; không cần cài đặt, không cần Internet.

![Checkshot – kiểm tra](docs/screenshot-light.png)

![Checkshot – lịch sử máy ảnh](docs/screenshot-history.png)

## Tính năng

- **Kéo & thả** một hoặc nhiều file, hoặc **cả thư mục**, vào cửa sổ (hoặc bấm *Mở file…* / `Ctrl+O`).
- Đọc **số lần chụp** từ dữ liệu MakerNote của hãng, kèm **nguồn dữ liệu** (tag/offset cụ thể) để dễ đối chiếu.
- Với máy có màn trập điện tử, hiển thị riêng **tổng số lần chụp** và **số lần chụp màn trập cơ** (khi file có lưu).
- Hiện thông tin máy: model, **số serial thân máy**, firmware, ống kính, ngày chụp.
- **Đồng hồ hao mòn màn trập**: so số lần chụp với **độ bền màn trập do hãng công bố**, hiển thị % đã dùng, số lần còn lại và trạng thái (tốt / qua nửa độ bền / gần hết / vượt độ bền). Dùng bộ đếm **màn trập cơ** khi file có lưu. Model chưa có dữ liệu thì có thể tự nhập độ bền.
- **Lịch sử theo từng thân máy** (theo số serial; máy Sony dùng mã nội bộ): mỗi lần kiểm tra được lưu tự động, có **biểu đồ** số lần chụp theo ngày chụp, **mức sử dụng trung bình/ngày** và **dự báo** thời điểm đạt độ bền công bố.
- **Sao chép báo cáo** (số shutter, % hao mòn, dự báo) để gửi khi mua bán máy; **xuất CSV** kết quả và lịch sử (mở bằng Excel, giữ đúng tiếng Việt).
- Giao diện sáng/tối, font **Be Vietnam Pro** hiển thị tiếng Việt chuẩn.
- Đọc rất nhanh (vài mili-giây mỗi file): chỉ đọc phần metadata, không đọc toàn bộ ảnh.
- Có thêm công cụ dòng lệnh `checkshot-cli` để kiểm tra hàng loạt (xuất text/JSON/CSV).

## Máy ảnh được hỗ trợ

| Hãng | Dòng máy đọc được số shutter | Ghi chú |
|---|---|---|
| **Nikon** | Hầu hết DSLR (D2 trở đi: D90, D700, D750, D850, D7500, D5…) và mirrorless Z (Z 5, Z 6/6II/6III, Z 7, Z 8, Z 9, Z fc, Z 50…) | Tổng số lần chụp (cơ + điện tử); thêm số **màn trập cơ** ở các đời mới. Coolpix, Nikon 1 không ghi số này. |
| **Sony** | NEX, SLT, A-mount ILCA, E-mount ILCE (A7/A7R/A7S/A9/A1 các đời, A6000–A6700, A7C/A7C II/A7CR…), DSLR-A đời cũ (A230–A900, A450/A500/A550) | Dữ liệu được giải mã từ tag 0x9050 (đã mã hóa). Các model 2023+ (A6700, A7C II, A7CR, A1 II…) chỉ ghi **số lần chụp màn trập cơ**. Dòng compact DSC/RX/ZV và A9 III không có. |
| **Canon** | EOS R5, R6, R6 Mark II, R7, R8, R10, R50, R100, R3, RP (firmware 1.0.1 và ≥ 1.6.0), 1D/1Ds, 1D/1Ds Mark II (N), 1D Mark III, PowerShot G5 X Mark II | **Đa số model Canon khác (5D IV, 6D, 80D, R, R5 II…) không ghi số shutter vào file** — chỉ đọc được qua cổng USB bằng phần mềm chuyên dụng. Phần mềm sẽ báo rõ trường hợp này. |
| **Pentax / Ricoh** | DSLR Pentax (K10D trở đi: K-5, K-3, K-1, KP, K-70, K-3 III…), Ricoh GR III/IIIx | Giá trị được giải mã bằng ngày/giờ chụp. Không tính lần chụp Live View/quay phim. |
| **Fujifilm** | Dòng X và GFX (X-T1 firmware 3 trở đi, X-T3, X-T4, X-H2S, X100V, GFX100S…) | Fujifilm không có bộ đếm màn trập chính thức; dùng **bộ đếm ảnh (ImageCount)**, gần đúng với số lần chụp, có thể bị reset khi cập nhật firmware. |
| Olympus/OM System, Panasonic, Leica, Hasselblad, Sigma | — | Các hãng này **không ghi số lần chụp vào file ảnh**; phần mềm vẫn đọc thông tin máy và giải thích cách xem (menu ẩn trên máy). |

**Định dạng file:** CR2, CR3, NEF, NRW, ARW, SR2, PEF, DNG (kể cả DNG chuyển bằng Adobe DNG Converter), RAF, ORF, RW2, SRW, JPEG (ảnh JPEG gốc từ máy cũng chứa số shutter).

## Cách dùng

1. Mở `checkshot.exe` (Windows) / `Checkshot.app` (macOS) / `checkshot` (Linux).
2. Kéo & thả **file ảnh mới nhất** chụp từ máy cần kiểm tra vào cửa sổ.
3. Đọc kết quả: con số lớn là số lần chụp **tại thời điểm chụp tấm ảnh đó**.

Tab **Lịch sử máy ảnh** hiển thị các máy đã kiểm tra, biểu đồ và dự báo. Dữ liệu lịch sử lưu trong `%APPDATA%\checkshot\data\history.csv` (Windows), `~/Library/Application Support/checkshot/` (macOS) hoặc `~/.local/share/checkshot/` (Linux).

Mẹo:
- Muốn biết số shutter hiện tại của máy: **chụp 1 tấm mới** rồi kiểm tra file đó.
- Dùng **file gốc** từ thẻ nhớ. Ảnh đã qua Lightroom/Photoshop xuất lại, gửi qua Zalo/Facebook… thường **bị mất MakerNote** nên không còn số shutter.
- Có thể kéo cả thư mục ảnh để so sánh nhiều máy cùng lúc rồi *Xuất CSV*.
- Trên Windows có thể kéo file thả thẳng lên biểu tượng `checkshot.exe`, hoặc dùng *Open with*.

### Dòng lệnh

```text
checkshot-cli DSC_0001.NEF
checkshot-cli --csv  D:\Anh\  > ketqua.csv
checkshot-cli --json IMG_0001.CR3
```

## Tải về / Build

**Bản build sẵn:** mỗi lần đẩy code lên GitHub, workflow *Build* (tab **Actions**) tạo file nén cho Windows, macOS, Linux. Tạo tag `v*` (ví dụ `v0.1.0`) để tự động đăng bản phát hành (Releases).

> Windows có thể hiện cảnh báo SmartScreen vì file chưa ký số: bấm *More info → Run anyway*.
> macOS: lần đầu mở bằng chuột phải → *Open*.

**Tự build** (cần [Rust](https://rustup.rs) ≥ 1.95):

```bash
cargo build --release
# Kết quả: target/release/checkshot(.exe) và target/release/checkshot-cli(.exe)
```

Chạy test:

```bash
cargo test
# Kiểm thử chống lỗi với thư mục file RAW thật (tùy chọn):
CHECKSHOT_SAMPLES=/duong/dan/thu-muc-raw cargo test --release -- --ignored
```

## Độ bền màn trập (độ hao mòn)

Phần trăm hao mòn = số lần chụp ÷ **độ bền màn trập do hãng công bố**. Bảng dữ liệu tích hợp sẵn ~95 model (`src/engine/shutter_life_data.rs`); **mỗi giá trị đều kèm link nguồn** (trang sản phẩm, thông cáo báo chí, catalogue của hãng hoặc trang thông số uy tín trích từ hãng) và hiện ngay trong phần mềm.

- Có dữ liệu: Nikon D3/D4/D5/D6, D700–D850, D500, D7000–D7500, Z 6, Z 7…; Canon 1D X các đời, 5D các đời, 6D, 7D, 80D/90D, EOS R, R1, R3, R5, R5 II, R6, R6 II, R6 III, R7…; Sony A1, A9/A9 II, A7R II–A7R V, A6400–A6700, A99 II; Fujifilm X-T2/X-T4/X-T5, X-H2/X-H2S, X-Pro2, GFX; Pentax K-1, K-3 các đời, KP, K-5.
- Nikon Z 8/Z 9, Sony A9 III: **không có màn trập cơ** — phần mềm báo rõ, không tính % hao mòn.
- Model mà hãng **không công bố** (vd. Sony A7 III/A7 IV, Nikon Z 6II/Z 5, Canon RP/R8/R10…): phần mềm không tự đoán; bạn có thể bấm **Nhập độ bền…** để tự điền.
- Với máy có bộ đếm màn trập cơ riêng (Nikon đời mới, Sony 2023+), % hao mòn được tính trên **số lần màn trập cơ**.

> Độ bền công bố là con số thử nghiệm trung bình của hãng, không phải giới hạn chắc chắn.

## Độ chính xác

Vị trí dữ liệu, điều kiện theo model và công thức giải mã của từng hãng được đối chiếu với tài liệu và mã nguồn **ExifTool** (Phil Harvey) — công cụ tham chiếu chuẩn cho metadata ảnh.

Đã kiểm chứng trên **76 file RAW thật** của 70+ model (kho mẫu raw.pixls.us) và các ảnh mẫu của ExifTool:

- Nikon, Sony, Pentax/Ricoh, Fujifilm, Canon EOS R5/R6/1D/1Ds Mark II/1D Mark III: **khớp 100%** với ExifTool, cả bộ đếm chính, bộ đếm màn trập cơ và các bộ đếm phụ.
- Canon EOS R7, R10, R3, R50, R8, R6 Mark II, RP: hỗ trợ theo các offset mới nhất của ExifTool 13.x; giá trị đọc được hợp lý với số thứ tự file (ví dụ R7 file `443A0159` → 157 lần chụp).
- Không có số shutter (Canon 5D IV/6D/80D/R/M50, Sony RX100 VII/A9 III, Olympus, Panasonic, Leica…): báo đúng là không có, đồng nhất với ExifTool.

Mỗi kết quả kèm **độ tin cậy** (Cao / Trung bình / Thấp) và ghi chú riêng của hãng, ví dụ: Sony có thể không đếm khi chụp Silent, Pentax không đếm Live View, Canon 1D Mark III chỉ đúng với một số máy.

Bộ phân tích được viết phòng thủ: mọi thao tác đọc đều kiểm tra biên, đã thử với hàng nghìn file bị cắt cụt/hỏng ngẫu nhiên mà không bị treo hay crash.

## Cấu trúc mã nguồn

```text
src/
  engine/              Bộ phân tích (không phụ thuộc giao diện)
    tiff.rs            Đọc cấu trúc TIFF/IFD an toàn
    container.rs       Nhận dạng định dạng: JPEG, CR3 (ISO-BMFF + CTMD), RAF, DNG, ORF, RW2…
    makernotes/        Giải mã MakerNote: nikon, canon, sony, pentax, fujifilm
    report.rs          Kết quả, xuất CSV
  gui/                 Giao diện egui (kéo thả, danh sách, chi tiết, theme)
  bin/checkshot-cli.rs Công cụ dòng lệnh
build.rs               Nhúng icon + thông tin phiên bản vào file .exe
```

## Ghi công

- Thông tin cấu trúc MakerNote tham khảo từ [ExifTool](https://exiftool.org) của Phil Harvey và cộng đồng.
- Font [Be Vietnam Pro](https://github.com/bettergui/BeVietnamPro) — SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).
- Giao diện: [egui / eframe](https://github.com/emilk/egui).
