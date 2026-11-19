# sync-fsm

Máy trạng thái một chu kỳ đồng bộ danh mục (kéo từ cloud, đẩy xuống máy chấm công) cùng chính sách thử lại.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-fsm`

## Input

- `Event::Tick`.
- `Event::Pulled(changes)`.
- `Event::Planned(ops)`.
- `Event::Applied`.
- `Event::ApplyFailed`.

## Output

- Trạng thái: `Idle`, `Pulling`, `Pushing`, `Synced`, `Failed`.
- `Vec<Effect>`: `Pull(since)`, `Apply(ops)`, `ScheduleRetry(delay)`, `Record`.

## Không làm

- Gọi cloud hay máy chấm công.
- Đọc đồng hồ.
- Quyết định nội dung lệnh (việc của `sync-planner`).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `tick_starts_pull_when_idle`: Idle + Tick đến hạn thì Pulling, Effect::Pull
- [ ] `pulled_changes_lead_to_pushing`: có thay đổi thì lập kế hoạch rồi Pushing
- [ ] `apply_success_moves_to_synced`: đẩy xong thì Synced
- [ ] `apply_failure_schedules_retry_with_growing_backoff`: lỗi thì lùi lịch, thời gian chờ tăng dần
- [ ] `retry_when_due_goes_back_to_pushing`: đến hạn thì thử lại
- [ ] `gives_up_to_dead_after_max_attempts`: quá số lần thì cảnh báo, không tự bỏ
- [ ] `tick_while_pushing_does_nothing`: đang đẩy thì Tick không sinh việc mới
