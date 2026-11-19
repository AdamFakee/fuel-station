//! Kênh quan sát cho công cụ dev (`tools/dev-console`). Chỉ biên dịch khi bật feature `debug`.
//!
//! Input: mọi thứ đi qua `edge-service` đáng xem: `Event` vào các FSM, `Effect` ra, khung RS-485 (hex, hướng, trụ),
//! event thô từ máy chấm công, trạng thái FSM của từng trụ, thay đổi cấu hình trạm.
//!
//! Output: một kênh broadcast (nhiều người đăng ký, mất bớt khi người nhận chậm) mà công cụ dev đọc.
//!
//! Nguyên tắc: **chỉ quan sát**. Không có đường nào từ kênh này ra điều khiển cột bơm (trừ khi chạy với thiết bị giả).
//! Kiểu gửi đi cần `serde::Serialize`: bật feature `serde` của `station-core` và các FSM.
//!
//! Raw: chưa có code.
