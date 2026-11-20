//! Unit test của `montech-codec`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.
//!
//! Khung mẫu lấy từ `docs/02-montech-protocol.md` (ví dụ của hãng và khung thật đã thu trên thiết bị).

use super::*;

/// Đổi chuỗi hex có dấu cách thành byte.
fn bytes(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|pair| u8::from_str_radix(pair, 16).expect("hex hợp lệ"))
        .collect()
}

/// Header của các ví dụ hãng: serial 1234, epoch bytes `08 F9 DA 60`.
fn vendor_header() -> Header {
    Header {
        serial: 1234,
        epoch: 0x60DA_F908,
    }
}

// ---- mã hóa ------------------------------------------------------------------------------------

/// khung 0x01 ON của hãng
#[test]
fn encodes_remote_on_frame_matching_vendor_example() {
    let frame = encode_request(
        vendor_header(),
        Request::SetRemoteControl(RemoteControl::On),
    );

    assert_eq!(frame, bytes("7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F"));
}

/// toàn bộ ví dụ lệnh của hãng
#[test]
fn encodes_every_vendor_example_request() {
    let cases = [
        (
            Request::SetRemoteControl(RemoteControl::On),
            "7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F",
        ),
        (
            Request::SetPumpPermission(PumpPermission::Allow),
            "7E 0B 02 D2 04 00 00 08 F9 DA 60 00 94 7F",
        ),
        (
            Request::SetVolumeMl(150_000),
            "7E 0E 03 D2 04 00 00 08 F9 DA 60 F0 49 02 00 2B 7F",
        ),
        (
            Request::ReadStatus,
            "7E 0B 04 D2 04 00 00 08 F9 DA 60 00 92 7F",
        ),
        (
            Request::PrintReceipt,
            "7E 0B 05 D2 04 00 00 08 F9 DA 60 00 93 7F",
        ),
        (
            Request::ReadExtendedStatus,
            "7E 0B 06 D2 04 00 00 08 F9 DA 60 00 90 7F",
        ),
    ];

    for (request, expected_hex) in cases {
        assert_eq!(
            encode_request(vendor_header(), request),
            bytes(expected_hex),
            "lệnh {request:?}"
        );
    }
}

/// giá trị của 0x01 và 0x02 ngược nhau
#[test]
fn pump_permission_is_inverted_compared_to_remote_control() {
    let header = vendor_header();
    let data_byte = |request| {
        let frame = encode_request(header, request);
        frame[frame.len() - 3] // byte cuối của Data, ngay trước CRC
    };

    assert_eq!(
        data_byte(Request::SetRemoteControl(RemoteControl::On)),
        0x01
    );
    assert_eq!(
        data_byte(Request::SetRemoteControl(RemoteControl::Off)),
        0x00
    );
    assert_eq!(
        data_byte(Request::SetPumpPermission(PumpPermission::Allow)),
        0x00
    );
    assert_eq!(
        data_byte(Request::SetPumpPermission(PumpPermission::Deny)),
        0x01
    );
}

/// CRC = XOR từ Length đến byte cuối của Data
#[test]
fn crc_is_xor_from_length_to_last_data_byte() {
    // Ví dụ chung của hãng: 7E 03 99 31 AB 7F, CRC = 03 ^ 99 ^ 31 = AB
    assert_eq!(crc(&[0x03, 0x99, 0x31]), 0xAB);
    // Rỗng thì là 0.
    assert_eq!(crc(&[]), 0x00);
}

/// serial 1234 -> D2 04 00 00; epoch, lít đều little-endian
#[test]
fn multi_byte_fields_are_little_endian() {
    let header = Header {
        serial: 1234,
        epoch: 0x0102_0304,
    };

    let frame = encode_request(header, Request::SetVolumeMl(0x0A0B_0C0D));

    // Data bắt đầu ở byte thứ 3: serial(4) epoch(4) lít(4)
    assert_eq!(&frame[3..7], &[0xD2, 0x04, 0x00, 0x00]);
    assert_eq!(&frame[7..11], &[0x04, 0x03, 0x02, 0x01]);
    assert_eq!(&frame[11..15], &[0x0D, 0x0C, 0x0B, 0x0A]);
}

// ---- giải mã ACK -------------------------------------------------------------------------------

/// status 0x00 thành công; mã khác là thất bại theo từng lệnh
#[test]
fn decodes_ack_success_and_failure_status() {
    let cases = [
        (
            "7E 0B 01 D2 04 00 00 08 F9 DA 60 00 97 7F",
            AckCommand::RemoteControl,
            AckOutcome::Success,
        ),
        (
            "7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F",
            AckCommand::RemoteControl,
            AckOutcome::Failed { code: 0x01 },
        ),
        (
            "7E 0B 02 D2 04 00 00 08 F9 DA 60 02 96 7F",
            AckCommand::PumpPermission,
            AckOutcome::Failed { code: 0x02 },
        ),
        (
            "7E 0B 03 D2 04 00 00 08 F9 DA 60 00 95 7F",
            AckCommand::SetVolume,
            AckOutcome::Success,
        ),
        (
            "7E 0B 03 D2 04 00 00 08 F9 DA 60 03 96 7F",
            AckCommand::SetVolume,
            AckOutcome::Failed { code: 0x03 },
        ),
        (
            "7E 0B 05 D2 04 00 00 08 F9 DA 60 00 93 7F",
            AckCommand::PrintReceipt,
            AckOutcome::Success,
        ),
        (
            "7E 0B 05 D2 04 00 00 08 F9 DA 60 05 96 7F",
            AckCommand::PrintReceipt,
            AckOutcome::Failed { code: 0x05 },
        ),
    ];

    for (hex, command, outcome) in cases {
        let reply = decode_reply(&bytes(hex)).expect("khung hợp lệ");
        assert_eq!(
            reply,
            Reply::Ack {
                command,
                header: vendor_header(),
                outcome
            },
            "khung {hex}"
        );
    }
}

/// ACK thật của 0x02 giống hệt khung gửi đi: giải mã vẫn ra thành công (người gọi tự chống echo)
#[test]
fn allow_request_frame_decodes_as_a_successful_ack() {
    let sent = encode_request(
        vendor_header(),
        Request::SetPumpPermission(PumpPermission::Allow),
    );

    let reply = decode_reply(&sent).expect("khung hợp lệ");

    assert_eq!(
        reply,
        Reply::Ack {
            command: AckCommand::PumpPermission,
            header: vendor_header(),
            outcome: AckOutcome::Success
        }
    );
}

// ---- giải mã trạng thái ------------------------------------------------------------------------

/// phản hồi 0x04: 21 byte Data. Ví dụ trong tài liệu ghi CRC BF nhưng XOR đúng là BB (lỗi đánh máy)
#[test]
fn decodes_status_0x04_with_21_data_bytes() {
    // Given: khung theo ví dụ của hãng, đã sửa CRC thành BB
    let frame =
        bytes("7E 17 04 D2 04 00 00 08 F9 DA 60 F0 49 02 00 00 00 00 00 9C 13 00 00 01 BB 7F");

    // When
    let reply = decode_reply(&frame).expect("khung hợp lệ");

    // Then
    assert_eq!(
        reply,
        Reply::Status(Status {
            header: vendor_header(),
            set_ml: 150_000,
            pumped_ml: 0,
            sale_seq: 5_020,
            state: PumpState::Waiting,
        })
    );
}

/// ví dụ 0x04 trong tài liệu ghi CRC BF, sai so với XOR: codec từ chối đúng như vậy
#[test]
fn status_example_in_doc_has_a_crc_typo() {
    let frame =
        bytes("7E 17 04 D2 04 00 00 08 F9 DA 60 F0 49 02 00 00 00 00 00 9C 13 00 00 01 BF 7F");

    assert_eq!(
        decode_reply(&frame),
        Err(FrameError::BadCrc {
            expected: 0xBB,
            found: 0xBF
        })
    );
}

/// phản hồi 0x06 có 37 byte data, đúng thứ tự trường (khung thật lần bơm #32)
#[test]
fn decodes_extended_status_0x06_with_37_data_bytes() {
    let frame = bytes(
        "7E 27 06 D2 04 00 00 6F 2F FD 6A 80 F0 FA 02 93 03 00 00 D6 53 00 00 A0 5B 00 00 D6 2E 02 00 43 34 33 00 20 00 00 00 03 DB 7F",
    );

    let reply = decode_reply(&frame).expect("khung hợp lệ");

    assert_eq!(
        reply,
        Reply::ExtendedStatus(ExtendedStatus {
            header: Header {
                serial: 1234,
                epoch: 0x6AFD_2F6F
            },
            set_ml: 50_000_000,
            pumped_ml: 915,
            cost: 21_462,
            price_per_liter: 23_456,
            total_ml: 143_062,
            total_cash: 3_355_715,
            sale_seq: 32,
            state: PumpState::Finished,
        })
    );
}

/// tiền = lít đã bơm x đơn giá / 1000 (làm tròn xuống), đúng với dữ liệu thật
#[test]
fn real_extended_status_cost_matches_price_times_volume() {
    let frame = bytes(
        "7E 27 06 D2 04 00 00 F9 6A FD 6A 20 A1 07 00 E1 64 00 00 37 3E 09 00 A0 5B 00 00 17 42 03 00 97 6C 4C 00 2D 00 00 00 03 C4 7F",
    );

    let Reply::ExtendedStatus(status) = decode_reply(&frame).expect("khung hợp lệ") else {
        panic!("đáng lẽ là ExtendedStatus");
    };

    assert_eq!(status.pumped_ml, 25_825);
    assert_eq!(status.cost, 605_751);
    assert_eq!(status.sale_seq, 45);
    assert_eq!(
        status.cost,
        status.pumped_ml * status.price_per_liter / 1000
    );
}

/// byte trạng thái trụ lạ thì lỗi, không đoán
#[test]
fn rejects_unknown_pump_state() {
    // Dựng khung 0x06 hợp lệ về cấu trúc, status = 0x09.
    let mut data = vec![0u8; EXTENDED_STATUS_DATA_LEN];
    data[EXTENDED_STATUS_DATA_LEN - 1] = 0x09;
    let frame = build_frame(CMD_READ_EXTENDED_STATUS, &data);

    assert_eq!(
        decode_reply(&frame),
        Err(FrameError::UnknownPumpState { code: 0x09 })
    );
}

// ---- khung hỏng --------------------------------------------------------------------------------

/// CRC sai thì trả FrameError
#[test]
fn rejects_frame_with_bad_crc() {
    // CRC đúng là 0x97
    let frame = bytes("7E 0B 01 D2 04 00 00 08 F9 DA 60 00 98 7F");

    assert_eq!(
        decode_reply(&frame),
        Err(FrameError::BadCrc {
            expected: 0x97,
            found: 0x98
        })
    );
}

/// Length lệch, thiếu 0x7E hoặc 0x7F thì trả FrameError
#[test]
fn rejects_frame_with_wrong_length_or_missing_markers() {
    // Length ghi 0x0C nhưng chỉ có 14 byte (phải là 15)
    assert_eq!(
        decode_reply(&bytes("7E 0C 01 D2 04 00 00 08 F9 DA 60 00 97 7F")),
        Err(FrameError::LengthMismatch {
            expected: 15,
            actual: 14
        })
    );
    // Thiếu 0x7E ở đầu
    assert_eq!(
        decode_reply(&bytes("7D 0B 01 D2 04 00 00 08 F9 DA 60 00 97 7F")),
        Err(FrameError::MissingStartMarker { found: 0x7D })
    );
    // Thiếu 0x7F ở cuối
    assert_eq!(
        decode_reply(&bytes("7E 0B 01 D2 04 00 00 08 F9 DA 60 00 97 00")),
        Err(FrameError::MissingEndMarker { found: 0x00 })
    );
}

/// khung bị cắt ngắn hoặc rỗng không được làm panic
#[test]
fn rejects_truncated_and_empty_input_without_panicking() {
    assert_eq!(decode_reply(&[]), Err(FrameError::TooShort { len: 0 }));
    assert_eq!(
        decode_reply(&[0x7E, 0x0B, 0x01]),
        Err(FrameError::TooShort { len: 3 })
    );
    // Cắt giữa khung thật: mất 0x7F cuối và vài byte
    let truncated = bytes("7E 0B 01 D2 04 00 00 08 F9");
    assert!(decode_reply(&truncated).is_err());
}

/// mã lệnh không thuộc 0x01 đến 0x06
#[test]
fn rejects_unknown_command() {
    // Ví dụ chung của hãng: 7E 03 99 31 AB 7F (cmd 0x99, CRC đúng)
    assert_eq!(
        decode_reply(&bytes("7E 03 99 31 AB 7F")),
        Err(FrameError::UnknownCommand { code: 0x99 })
    );
}

/// Data không đúng độ dài của lệnh: 0x06 mà chỉ 9 byte Data
#[test]
fn rejects_reply_with_wrong_data_length() {
    let frame = bytes("7E 0B 06 D2 04 00 00 08 F9 DA 60 00 90 7F");

    assert_eq!(
        decode_reply(&frame),
        Err(FrameError::BadDataLength {
            command: 0x06,
            expected: 37,
            actual: 9
        })
    );
}

// ---- khung thật --------------------------------------------------------------------------------

/// giải mã các khung thật đã thu trên thiết bị (docs/02, mục 7)
#[test]
fn decodes_real_captured_frames() {
    let acks = [
        (
            "7E 0B 01 D2 04 00 00 2A 0E FD 6A 00 6F 7F",
            AckCommand::RemoteControl,
            0x6AFD_0E2A,
        ),
        (
            "7E 0B 02 D2 04 00 00 36 0E FD 6A 00 70 7F",
            AckCommand::PumpPermission,
            0x6AFD_0E36,
        ),
        (
            "7E 0B 03 D2 04 00 00 36 0E FD 6A 00 71 7F",
            AckCommand::SetVolume,
            0x6AFD_0E36,
        ),
        (
            // 0x02 OFF (dừng): trụ vẫn trả status 00
            "7E 0B 02 D2 04 00 00 5C 24 FC 6A 00 31 7F",
            AckCommand::PumpPermission,
            0x6AFC_245C,
        ),
    ];
    for (hex, command, epoch) in acks {
        assert_eq!(
            decode_reply(&bytes(hex)),
            Ok(Reply::Ack {
                command,
                header: Header {
                    serial: 1234,
                    epoch
                },
                outcome: AckOutcome::Success
            }),
            "khung {hex}"
        );
    }

    // Khung "đang khởi động": toàn bộ trường số bằng 0
    let starting = bytes(
        "7E 27 06 D2 04 00 00 0B 24 FC 6A 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4E 7F",
    );
    let Reply::ExtendedStatus(status) = decode_reply(&starting).expect("khung hợp lệ") else {
        panic!("đáng lẽ là ExtendedStatus");
    };
    assert_eq!(status.state, PumpState::Starting);
    assert_eq!(status.pumped_ml, 0);
    assert_eq!(status.header.epoch, 0x6AFC_240B);
}

// ---- khứ hồi -----------------------------------------------------------------------------------

/// mọi khung mã hóa ra đều qua kiểm tra cấu trúc và CRC của chính codec này
#[test]
fn every_encoded_request_passes_frame_validation() {
    let header = Header {
        serial: 0xFFFF_FFFF,
        epoch: 0,
    };
    let requests = [
        Request::SetRemoteControl(RemoteControl::Off),
        Request::SetPumpPermission(PumpPermission::Deny),
        Request::SetVolumeMl(u32::MAX),
        Request::ReadStatus,
        Request::PrintReceipt,
        Request::ReadExtendedStatus,
    ];

    for request in requests {
        let frame = encode_request(header, request);
        let (command, _data) = split_frame(&frame).expect("khung tự mã hóa phải hợp lệ");
        assert_eq!(command, command_code(request), "lệnh {request:?}");
    }
}
