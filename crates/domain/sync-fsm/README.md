# sync-fsm

Lịch KÉO danh mục từ cloud và chính sách thử lại. Việc đẩy xuống máy chấm công tính riêng từng máy ở `edge-service::sync_task`.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-fsm`

## Input

- `Event::Tick(now)`: nhịp đồng hồ.
- `Event::Pulled { at }`, `Event::PullFailed { at }`: kết quả kéo từ cloud.
- `Event::SyncNow`: đồng bộ ngay.

## Output

- Trạng thái: `Idle`, `Pulling`, `Synced`, `Failed`.
- `Vec<Effect>`: `Pull`, `RecordSynced`, `ScheduleRetry { attempt, retry_at }`.
- `SyncPolicy`: chu kỳ và thời gian lùi lịch (gấp đôi mỗi lần, có trần). Mặc định: 60 s, 5 s, 60 s.

## Không làm

- Gọi cloud.
- Đọc đồng hồ.
- Đẩy xuống máy chấm công hay giữ dữ liệu đồng bộ (`sync_cursor`, `terminal_sync`).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Một chu kỳ

```
Idle/Synced --Tick đến hạn--> Pulling --Pulled--> Synced (hẹn chu kỳ sau)
                                 |
                             PullFailed
                                 v
                              Failed (lùi lịch) --Tick đến hạn--> Pulling
```

## Quyết định thiết kế

- **Chỉ lo việc kéo.** Trước đây kéo và đẩy chung một chu kỳ: một máy chấm công mất kết nối làm trạm ngừng kéo danh mục (kể cả lệnh ngừng
  trụ, thu hồi thẻ) và sau vài lần thì dừng hẳn. Giờ việc đẩy có lịch thử lại riêng cho từng máy.
- **Không bao giờ bỏ:** trạm mất mạng lâu rồi có lại phải tự kéo tiếp. Thời gian chờ không vượt chu kỳ bình thường.
- **Sự kiện đến muộn hoặc không hợp** bị bỏ qua, không đổi trạng thái.
- Bảng chuyển trạng thái là một `match` phẳng trên `(trạng thái, sự kiện)`, không `_ =>`; `Tick` chưa đến hạn bị chặn trước.
