# adapter-sqlite

Cài các port lưu trữ bằng SQLite: Directory, SalesStore, AuditLog, OutboxQueue, PartyRepo.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-sqlite`

## Input

- Lời gọi từ các port: `resolve`, `save(sale)`, `append(audit)`, `fetch_due`, `apply(changes)`...

## Output

- `Person`, `Unknown`, danh sách bản ghi chờ đẩy, hoặc `PortResult` ok/lỗi.

## Không làm

- Chứa luật nghiệp vụ (luật ở `access-policy`).
- Gọi adapter khác.
- Quyết định khi nào ghi (việc của `edge-service`).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `migrations` | Chạy file `migrations/*.sql` theo thứ tự, ghi phiên bản đã áp. |
| `directory` | Cài `Directory` (chỉ đọc). |
| `sales_store` | Cài `SalesStore`: ghi `sale` và dòng `outbox` trong MỘT giao dịch. |
| `audit_log` | Cài `AuditLog`: chỉ thêm. |
| `outbox_queue` | Cài `OutboxQueue`: lấy dòng đến hạn, backoff, `dead`. |
| `party_repo` | Cài `PartyRepo`: áp thay đổi + dời cursor trong một giao dịch. |

## File khác

- `migrations/0001_init.sql`

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `migration_applies_cleanly_on_empty_database`: chạy 0001_init.sql trên DB trống
- [ ] `vehicle_cannot_have_face_or_fingerprint_credential`: ràng buộc xe chỉ có thẻ
- [ ] `active_credential_code_is_unique_but_reusable_after_revoke`: trùng mã đang hiệu lực bị chặn, thu hồi rồi dùng lại được
- [ ] `session_state_rejects_invalid_transition`: trigger chặn bước nhảy sai
- [ ] `sale_and_outbox_are_written_atomically`: lỗi giữa chừng thì cả hai cùng hoàn tác
- [ ] `auth_log_is_append_only`: không sửa được dòng đã ghi
- [ ] `outbox_sent_rows_are_final_and_content_immutable`: dòng đã gửi không đổi lại
- [ ] `apply_changes_rolls_back_cursor_on_failure`: lỗi thì không dời cursor
- [ ] `stale_version_does_not_overwrite_newer`: version cũ không ghi đè bản mới
- [ ] `pump_has_at_most_one_sensor_and_one_terminal`: một trụ một cảm biến, một máy chấm công
- [ ] `station_config_view_hides_terminal_password`: view station_config không có mật khẩu
- [ ] `station_config_issues_reports_pump_missing_sensor_or_terminal`: phát hiện trụ thiếu cảm biến hoặc máy chấm công
- [ ] `com_port_and_terminal_address_are_unique`: COM trùng, địa chỉ máy chấm công trùng bị DB chặn
- [ ] `applying_topology_change_is_atomic_with_cursor`: áp cấu hình trạm và dời cursor trong một giao dịch
- [ ] `session_records_which_pump_and_keeps_name_snapshot`: phiên ghi lại trụ nào (mã và tên lúc đó)
- [ ] `passes_directory_contract_suite`: chạy bộ test hợp đồng của station-testkit

## Ghi chú

- Dùng SQLite trong bộ nhớ (`:memory:`) để test nhanh, không cần phần cứng.
- Schema nằm ở `migrations/0001_init.sql` (chép từ `docs/07-local-data.md`, đã chạy thử).
