# sync-fsm

Máy trạng thái một chu kỳ đồng bộ danh mục (kéo từ cloud, đẩy xuống máy chấm công) cùng chính sách thử lại.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-fsm`

## Input

- `Event::Tick(now)`: nhịp đồng hồ.
- `Event::Pulled`, `Event::PullFailed { at }`: kết quả bước kéo từ cloud.
- `Event::Applied { at }`, `Event::ApplyFailed { at }`: kết quả bước đẩy xuống máy chấm công.
- `Event::SyncNow`: đồng bộ ngay; cũng là cách gửi lại khi đã `Dead`.

## Output

- Trạng thái: `Idle`, `Pulling`, `Pushing`, `Synced`, `Failed`, `Dead`.
- `Vec<Effect>`: `Pull`, `Push`, `RecordSynced`, `ScheduleRetry { stage, attempt, retry_at }`, `GiveUp { stage, attempts }`.
- `SyncPolicy`: chu kỳ, thời gian lùi lịch (gấp đôi mỗi lần, có trần), số lần lỗi tối đa. Mặc định: 60 s, 5 s, 5 phút, 8 lần.

## Không làm

- Gọi cloud hay máy chấm công.
- Đọc đồng hồ.
- Quyết định nội dung lệnh (việc của `sync-planner`) hay giữ dữ liệu đồng bộ (`sync_cursor`, `terminal_sync`).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Một chu kỳ

```
Idle/Synced --Tick đến hạn--> Pulling --Pulled--> Pushing --Applied--> Synced (hẹn chu kỳ sau)
                                 |                   |
                             PullFailed          ApplyFailed
                                 v                   v
                              Failed (lùi lịch) --Tick đến hạn--> thử lại ĐÚNG bước đã lỗi
                                 | quá số lần
                                 v
                               Dead (cảnh báo, chờ SyncNow, không tự bỏ)
```

Vỏ ngoài (`edge-service`) làm gì khi nhận Effect:

| Effect | Việc của vỏ ngoài | Báo lại |
|---|---|---|
| `Pull` | đọc `sync_cursor`, gọi cloud, áp thay đổi vào DB trong một giao dịch, dời con trỏ | `Pulled` hoặc `PullFailed` |
| `Push` | đọc `terminal_sync` còn việc (mỗi dòng một người), tính dấu vân tay bằng `sync-planner`, gửi chuỗi lệnh của người đó xuống máy, ghi `pushed_fingerprint` | `Applied` hoặc `ApplyFailed` |
| `RecordSynced` | ghi log, số liệu | không |
| `ScheduleRetry` | ghi log, cập nhật `attempts` và `next_attempt_at` | không |
| `GiveUp` | cảnh báo người vận hành (`terminal_sync.state = dead`) | không |

## Quyết định thiết kế

- **Máy không mang dữ liệu**, chỉ điều phối các bước: không có `Pulled(changes)` hay `Planned(ops)` như README cũ. Thay đổi kéo về đã nằm trong
  DB, lệnh đẩy do `sync-planner` tính từ DB (trạng thái mong muốn của từng người). Nhờ vậy crate này không phụ thuộc `sync-planner`, và không có hai nơi cùng giữ dữ liệu.
- **Luôn đi qua `Push` sau `Pull`**, kể cả khi lần kéo không có gì mới: máy chấm công mới thêm hoặc dòng `terminal_sync` còn tồn vẫn cần đẩy.
  Không có việc gì thì vỏ ngoài báo `Applied` ngay.
- **Thử lại đúng bước đã lỗi** (`Failed { stage }`): kéo lỗi (chưa có mạng) thì kéo lại, đẩy lỗi thì không kéo lại.
- **`Dead` không tự bỏ**: chỉ `SyncNow` mới chạy lại. Lần chạy đầu chưa có mạng cũng đi đường này (lùi lịch rồi chờ), khớp `docs/07-local-data.md` mục 2.4.
- **Đếm lỗi theo bước**: kéo thành công thì số lần lỗi của bước đẩy bắt đầu từ 0; thành công cả chu kỳ thì đếm lại từ đầu.
- **Sự kiện đến muộn hoặc không hợp** (ví dụ `Applied` khi đang kéo) bị bỏ qua, không đổi trạng thái.
- Bảng chuyển trạng thái là một `match` phẳng trên `(trạng thái, sự kiện)`, không `_ =>`; `Tick` chưa đến hạn bị chặn ở bước 1.

## Test (16 test, đều đạt)

Bắt đầu: `tick_starts_pull_when_idle`, `pulled_changes_lead_to_pushing`, `synced_waits_for_next_interval_before_pulling_again`.

Thành công: `apply_success_moves_to_synced`, `full_cycle_pull_push_synced_then_next_cycle`, `success_resets_the_failure_count_for_the_next_cycle`.

Lỗi và thử lại: `apply_failure_schedules_retry_with_growing_backoff`, `backoff_doubles_each_time_but_never_exceeds_the_cap`,
`retry_when_due_goes_back_to_pushing`, `pull_failure_retries_the_pull_stage`, `gives_up_to_dead_after_max_attempts`,
`sync_now_revives_a_dead_machine`.

Không sinh việc thừa: `tick_while_pushing_does_nothing`, `tick_and_sync_now_while_pulling_do_nothing`,
`sync_now_while_synced_starts_a_cycle_immediately`, `late_or_mismatched_results_are_ignored`.
