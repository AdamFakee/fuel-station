# edge-service

Chương trình chạy trên mini server: nối adapter vào port, điều phối các FSM, chạy các task nền.

**Tầng:** Application  ·  **Thư mục:** `crates/app/edge-service`

## Input

- Cấu hình cục bộ TỐI THIỂU: địa chỉ server, mã trạm, token, thư mục dữ liệu. (Trụ, cảm biến, cổng COM, máy chấm công đều LẤY TỪ SERVER.)
- `IdentityEvent` từ `IdentitySource` (mỗi trụ một luồng, theo máy chấm công của trụ).
- `DriverReply` từ `PumpDriver`.
- Nhịp thời gian từ `Clock`.
- Thay đổi danh mục từ `MasterDataSource`.

## Output

- Event đưa vào các FSM; thực thi Effect: gửi lệnh xuống bộ số, phát thông báo, lưu phiên và giao dịch, ghi nhật ký, đẩy outbox, đẩy danh mục xuống máy chấm công.
- Log có cấu trúc qua crate `log`.

## Không làm

- Chứa luật nghiệp vụ (luật nằm ở FSM và `access-policy`). Controller chỉ biến thứ nhận được thành `Event`, đưa vào FSM, và thực thi `Effect`.
- Để một task hỏng làm sập vòng điều khiển cột bơm.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`, `pairing-fsm`, `pump-fsm`, `access-policy`, `sync-fsm`, `sync-planner`, `topology-planner`, `adapter-hikvision`, `adapter-montech-serial`, `adapter-sqlite`, `adapter-cloud-http`
- Dev-dependency: `station-testkit` (thiết bị giả), `rusqlite` (test đọc DB bằng kết nối riêng).
- Thư viện ngoài: `log`, `ctrlc`, `thiserror`.
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Kiến trúc

```text
main ── đọc cấu hình, mở DB, dựng Ports + RealDevices, EdgeService::run ── Ctrl+C ──> shutdown (khóa các trụ)

EdgeService::step()  (mỗi 500 ms)
 ├─ SyncRunner.tick        sync-fsm: Pull (MasterDataSource -> PartyRepo.apply) rồi Push (dấu vân tay từng người, sync-planner -> TerminalAdmin)
 ├─ Supervisor.reconcile   PartyRepo.station_config -> topology-planner (validate, plan) -> bật, dừng, nối lại trụ
 ├─ OutboxRelay.run_once   OutboxQueue.due -> CloudSink.publish -> mark_sent / mark_failed
 └─ (chế độ inline) Supervisor.step_pumps

Mỗi trụ: PumpWorker = IdentitySource + PumpController  (một thread, hoặc inline khi test)
 PumpController.on_identity: Directory -> access-policy -> AuditLog -> pairing-fsm -> (ghép đủ cặp) SalesStore.open_session -> AuditLog -> pump-fsm
 PumpController.tick:        hỏi trạng thái bộ số (PumpDriver) -> pump-fsm; hết giờ chờ bóp cò; thử khóa lại khi Faulted; thử lưu lại giao dịch chưa lưu được
```

- **Chế độ chạy trụ** (`ExecutionMode`): `Threaded` (mỗi trụ một thread, chạy thật) và `Inline` (không thread, bên ngoài gọi `step()`, dùng cho test nên xác định và không cần `sleep`).
  Đã chốt **port đồng bộ + thread** (xem `docs/05-project-structure.md` mục 4).
- **`DeviceFactory`** là nơi duy nhất tạo thứ chạm thiết bị. Bản thật là `RealDevices` (cổng COM và ISAPI); test cắm bản giả của `station-testkit`.
- **`Ports`** gom các port lưu trữ và đồng hồ dùng chung (`Arc<dyn ...>`).

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `config` | Đọc cấu hình cục bộ tối thiểu (`khóa = giá trị`). KHÔNG chứa trụ hay cổng COM; khóa lạ là lỗi. |
| `wiring` | `Ports`, `DeviceFactory`, `ServiceSettings`, `EdgeService` (vòng điều phối). Composition root. |
| `pump_controller` | Điều khiển MỘT trụ: danh tính, ghép cặp, mở khóa, bơm, ghi giao dịch. Nơi các FSM thuần được "chạy thật". |
| `pump_task` | `PumpWorker` (luồng sự kiện + controller) và thread của một trụ. |
| `topology_task` | `Supervisor`: so khớp cấu hình trạm với các trụ đang chạy. Chỉ dừng hay đóng cổng khi trụ đã khóa. |
| `sync_task` | `SyncRunner` (kéo và đẩy danh mục) và `SwappableAdmin` (đường quản trị có thể đổi bản khi danh sách máy đổi). |
| `outbox_relay` | Đẩy outbox lên cloud, lùi lịch, `dead` khi bị từ chối. |
| `real_devices` | `DeviceFactory` thật: `SerialTransport` + `MontechPumpDriver`, `UreqHttp` + các adapter Hikvision. |
| `mapping` | Đổi qua lại kiểu của FSM, của port và của `topology-planner`. |
| `system_clock` | `SystemClock`: nơi duy nhất chạm đồng hồ thật. |
| `main` | Điểm vào: không có logic. Nguồn danh mục là `FileMasterData` nếu cấu hình có `catalog_file`, không thì bản giả; cloud là bản giả (server chưa có). |

## Các quy tắc an toàn đã cài

- **Ghi trước khi hành động (write-ahead):** dòng `unlock_requested` được ghi TRƯỚC khi gửi lệnh mở khóa; ghi lỗi thì không mở, phiên bị hủy.
- **Không chắc thì từ chối (fail closed):** không ghi được nhật ký của một lượt chấp nhận thì từ chối; trạng thái bộ số cũ hơn 5 giây thì không mở; không tra được danh mục thì từ chối.
- **Luôn khóa lại:** khóa lúc khởi động và lúc tắt; `Faulted` được thử khóa lại mỗi 10 giây; `SetLimit` bị từ chối thì đóng van ngay.
- **Không mất giao dịch:** lưu giao dịch lỗi thì giữ trong bộ nhớ và thử lại mỗi nhịp; giao dịch và outbox cùng một giao dịch DB.
- **Bơm nhanh hơn nhịp hỏi:** nếu bơm xong giữa hai lần hỏi trạng thái (đổ ít xăng hoặc chạm hạn mức) mà chưa lần hỏi nào thấy `Pumping`, controller nhớ số thứ tự lần bơm lúc trụ còn
  khóa và đưa thêm một quan sát `Pumping` trước khi `Finished`, để `pump-fsm` ghi giao dịch (nếu không, lần bơm đó mất). Có test `a_short_fill_that_finishes_between_two_polls_is_still_recorded`.
- **Không dừng trụ đang bơm:** thay đổi cấu hình chỉ áp khi trụ đã khóa (`topology-planner` quyết, `Supervisor` thực thi).
- **Cô lập:** mỗi trụ một thread; một trụ không dựng được (cổng COM lỗi) không cản trụ khác, vòng sau tự thử lại; cấu hình server sai thì từ chối cả bản và giữ nguyên các trụ đang chạy.

## Test (47 test đạt)

Mỗi luồng trong `docs/architecture.html` một file trong `tests/`, chạy `EdgeService` thật với **SQLite thật** (tệp tạm) và thiết bị giả; bộ dựng chung ở `tests/common/harness.rs`
(đồng hồ tua tay, chế độ inline nên mỗi test xác định).

- [x] `flow_1_normal_fueling` (3): mặt + thẻ xe, mở khóa đúng thứ tự, bơm, ghi giao dịch, khóa lại; dừng ở hạn mức; đổ ít xăng không mất giao dịch
- [x] `flow_2_ready_timeout` (2): nhắc 20 s, khóa 60 s, ghi `timed_out`; bóp cò kịp thì không bị khóa
- [x] `flow_3_unlock_failed` (3): `SetLimit` bị từ chối thì đóng van; khóa cũng lỗi thì `Faulted` rồi tự khóa lại; trụ sự cố từ chối mở mới
- [x] `flow_4_external_pumping` (2): bơm ngoài hệ thống bị chiếm quyền và khóa, không có giao dịch; `Finished` cũ không bị coi là bơm lậu
- [x] `flow_5_auth_rejected` (4): `Unknown`, `Blocked`, `Expired`; quẹt lẻ; hết cửa sổ ghép cặp; sự kiện trùng chỉ xử lý một lần
- [x] `flow_6_catalog_sync` (4): kéo, lưu, đẩy xuống mọi máy theo thứ tự (người trước, rồi thẻ và mặt); người bị cấm không được đẩy; đẩy tăng dần
- [x] `flow_7_terminal_offline_retry` (3): máy tắt thì thử lại theo lùi lịch và không cản máy khác; máy từ chối thì `dead`
- [x] `flow_8_revoke_card` (3): thu hồi thẻ có hiệu lực ngay (kể cả khi máy offline), thẻ bị xóa khỏi máy sau
- [x] `flow_9_startup_from_server_config` (3): chưa có mạng thì chờ; có mạng thì dựng 3 trụ và khóa từng bộ số; cấu hình sai bị từ chối cả bản; trụ lỗi cổng COM không cản trụ khác
- [x] `flow_10_disable_pump_while_running` (3): đang bơm thì không dừng; khóa xong mới dừng; trụ rảnh dừng ngay và bật lại được; trụ đang chờ ghép cặp dừng được
- [x] `safety` (5): trạng thái bộ số cũ thì không mở; mất bộ số khi đang bơm thì `aborted`; đúng từng mililít; hai lần bơm liên tiếp tách riêng
- [x] `outbox_relay` (3): lỗi tạm thời lùi lịch rồi gửi được; bị từ chối thì `dead`; cloud hỏng không ảnh hưởng việc bơm
- [x] `threaded_mode` (1): trọn một lần đổ xăng với mỗi trụ một thread thật
- [x] `catalog_file` (1): tệp catalog làm nguồn danh mục: dựng trụ, đẩy người xuống máy, quẹt thẻ mở khóa; sửa tệp thì 61 giây sau người mới được đẩy
- [x] `config` (7): cấu hình tối thiểu, tùy chọn, không cho cấu hình phần cứng cục bộ, lỗi, token không lọt ra `Debug`

## Chạy

```powershell
cargo run -p edge-service -- edge.conf
```

`edge.conf` mẫu: xem đầu `src/config.rs`. Nguồn danh mục đang là dữ liệu giả của `adapter-cloud-http` (300 tài xế, 150 xe, 3 trụ), nên **bản chạy thật cần cổng COM `COM1` đến `COM3` và 3 máy chấm công
ở `192.168.1.101` đến `103`** theo dữ liệu giả; sửa `mock_data.rs` cho khớp thiết bị thật khi thử.

### Nguồn danh mục khi dev: `catalog_file`
Thêm `catalog_file = D:\fuel-station\dev\catalog.json` vào `edge.conf` thì danh mục (trụ, bộ số, máy chấm công, tài xế, xe, thẻ, mặt) đọc từ tệp đó thay cho dữ liệu giả. Tệp do `tools/dev-console` soạn
(định dạng ở `adapter-cloud-http/src/catalog.rs`); mỗi lần lưu tăng `revision` nên chu kỳ đồng bộ kế tiếp thấy ngay. Khi có server thật, bỏ khóa này.

## Chưa làm hoặc chưa kiểm chứng

- **Chưa chạy trên thiết bị thật:** `RealDevices` chỉ ghép các adapter đã có (xem README của `adapter-montech-serial` và `adapter-hikvision`).
- **Giao dịch chưa có số tiền, đơn giá, tổng tích lũy:** `DriverReply::Status` của port chưa mang các trường này (adapter đã giải mã được lệnh `0x06` nhưng port chỉ chuyển lượng và số thứ tự lần bơm). Giao dịch ghi `pumped_ml` và `seq`; thêm các trường cho đối soát khi cần.
- **Biển số xe chưa vào giao dịch** (`Person` không có `plate`; chỉ có ở `PartyRecord`).
- **Chưa có `debug_bus`** (feature `debug`, kênh quan sát cho `tools/dev-console`).
- **Chưa có API cho người vận hành** (`SyncNow`, gửi lại dòng `dead`...): `EdgeService::sync_now` đã có, chưa có đường gọi từ ngoài.
- **Server thật:** `main` dùng `FileMasterData` (hoặc `MockMasterData`) và `MockCloudSink`; đổi khi có server.
- **Lưu `cursor` và danh mục qua lần khởi động lại:** đã có (DB bền); khi khởi động lại, cấu hình trạm đã lưu được dùng ngay, kể cả khi chưa có mạng (xem `flow_9`: DB cũ dựng lại trụ).
