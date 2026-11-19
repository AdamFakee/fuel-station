# Quy tắc unit test và cách test

Mục tiêu: lõi test được bằng `cargo test` trong vài mili giây, không cần phần cứng, mạng hay đồng hồ thật.
Mỗi crate đã có sẵn `src/tests.rs` kèm danh sách test cần viết (đang `#[ignore]`). Bạn chỉ việc bỏ `ignore` và viết thân test.

## 1. Các loại test và đặt ở đâu

| Loại | Test gì | Đặt ở | Cần gì |
|---|---|---|---|
| **Unit** | một hàm, một FSM, một luật | `src/tests.rs` của crate | không gì cả (thuần) |
| **Hợp đồng (contract)** | một port: cùng một bộ test chạy với bản giả **và** adapter thật | `station-testkit/src/contract.rs`, gọi từ `tests.rs` của adapter | bản giả hoặc thiết bị |
| **Adapter** | phần dịch của adapter, không cần thiết bị (parse, ánh xạ event) | `src/tests.rs` của adapter | không |
| **Phần cứng** | adapter nói chuyện với thiết bị thật | `src/tests.rs`, `#[ignore = "hardware"]` | thiết bị |
| **Tích hợp (luồng)** | cả luồng nghiệp vụ, ghép FSM + bản giả | `edge-service/tests/flow_*.rs` | chỉ bản giả |

Tám file `flow_*.rs` khớp tám luồng trong `docs/architecture.html`. Mỗi luồng của hoạt ảnh là một test tích hợp.

## 2. Quy tắc viết unit test

1. **Tên test là một câu mô tả hành vi**, bằng tiếng Anh, không tiền tố `test_`:
   `pairs_when_driver_then_vehicle_within_window`, `rejects_frame_with_bad_crc`. Đọc tên là biết đặc tả.
2. **Bố cục Given / When / Then** (có thể ghi comment), mỗi test kiểm **một hành vi**.
3. **Không đồng hồ thật, không `sleep`, không mạng, không file.** Thời gian là tham số (`TimeMs`) hoặc `ManualClock`.
   (Clippy cấm `Instant::now`, `thread::sleep`, `std::fs` ở tầng lõi, kể cả trong test.)
4. **Kiểm biên.** Với mốc thời gian: ngay trước, đúng bằng và ngay sau ranh giới (59 999 ms, 60 000 ms, 60 001 ms).
5. **Test theo bảng** khi nhiều ca cùng cấu trúc (xem `only_timeout_and_unavailable_are_retryable` trong `station-core`).
6. **Fake viết bằng tay trong `station-testkit`**, không dùng thư viện mock tự động. Fake đơn giản, đọc được, tái dùng cho mọi test.
7. **Dữ liệu thật hơn dữ liệu bịa.** Khung Montech và event Hikvision thật đặt ở `station-testkit/fixtures/` (đã bỏ thông tin cá nhân).
8. **Mỗi lỗi đã gặp thêm một test hồi quy**, đặt tên theo hành vi sai đã sửa.
9. **Test phải đỏ trước khi code đúng.** Viết test trước hoặc song song; nếu chưa từng thấy nó đỏ thì chưa chắc nó kiểm được gì.
10. Trong module test được dùng `use super::*;`, `unwrap()`, `expect()`, `panic!` (đã cho phép ở `clippy.toml`).

### Mẫu

```rust
#[test]
fn locks_and_records_timed_out_when_ready_timeout_elapses() {
    // Given: cột đang READY từ mốc 0
    let mut fsm = PumpFsm::ready_at(TimeMs(0));

    // When: Tick đúng mốc hết hạn 60 s
    let effects = fsm.handle(Event::Tick(TimeMs(60_000)));

    // Then: khóa lại và ghi nhận timed_out
    assert_eq!(fsm.state(), State::Locking);
    assert!(effects.contains(&Effect::Record(Outcome::TimedOut)));
}
```

(`PumpFsm`, `Event`... là ví dụ minh họa, bạn tự định nghĩa.)

## 3. Test khung và cách làm việc với chúng

Mỗi test cần có đã được tạo sẵn dạng:

```rust
#[test]
#[ignore = "TODO: viết test này"]
fn pairs_when_driver_then_vehicle_within_window() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
```

- `cargo test` bình thường: các test này hiện `ignored` (xanh), cho bạn một **danh sách việc cần làm**.
- Viết xong: **bỏ `#[ignore]`, thay `panic!` bằng thân test thật.** Nếu bỏ `ignore` mà quên viết thì test **đỏ** (không đạt giả).
- Xem danh sách còn lại: `cargo test -p pairing-fsm -- --ignored --list`.
- Test cần thiết bị: `#[ignore = "hardware"]`, chạy riêng bằng `cargo test -p adapter-hikvision -- --ignored`.

Nên làm theo thứ tự trong README của từng crate. Mỗi README có mục "Test cần có" dạng checklist.

## 4. Test hợp đồng cho port

Với mỗi port, viết **một** hàm trong `station-testkit/src/contract.rs`, ví dụ:

```rust
pub fn pump_driver_contract(driver: &mut impl PumpDriver) { /* ... */ }
```

Rồi gọi nó từ `tests.rs` của bản giả (`SimPump`) và của adapter thật (đánh `#[ignore = "hardware"]`). Cả hai phải qua cùng
một bộ kiểm tra thì bản giả mới đáng tin để thay thiết bị khi test lõi.

## 5. Chạy

| Muốn | Lệnh |
|---|---|
| Tất cả (như trước khi commit) | `.\scripts\check.ps1` |
| Test một crate | `cargo test -p pump-fsm` |
| Một test theo tên | `cargo test -p pump-fsm locks_and_records` |
| Cả test đang `ignore` (mô phỏng bỏ ignore) | `cargo test -p pump-fsm -- --ignored` |
| Hiện in ra trong test | `cargo test -p pump-fsm -- --nocapture` |
| Chỉ test tích hợp | `cargo test -p edge-service --test flow_1_normal_fueling` |

## 6. Khi nào xong một việc (definition of done)

- Test của hành vi đã viết, chạy xanh, và từng đỏ trước khi code đúng.
- `.\scripts\check.ps1` xanh (ranh giới crate, fmt, clippy `-D warnings`, test).
- README của crate và tài liệu liên quan đã cập nhật nếu đổi hành vi.

## 7. Chưa ép (có chủ đích)

- **Độ phủ (coverage):** chưa đặt ngưỡng. Có thể dùng `cargo-llvm-cov` khi muốn, nhưng ngưỡng cứng dễ sinh test vô nghĩa.
- **Property-based test** (`proptest`): hợp với `montech-codec` (mã hóa rồi giải mã phải trả đúng giá trị ban đầu). Chưa thêm
  thư viện; thêm khi cần.
