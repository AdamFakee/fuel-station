//! Test của nền tảng. Cũng là MẪU để bạn viết test cho các crate khác: tên là câu mô tả hành vi,
//! bố cục Given / When / Then, kiểm biên, không dùng đồng hồ thật. Quy ước: `docs/09-testing.md`.

use std::error::Error as _;
use std::io;

use super::{DurationMs, ErrorKind, Ml, PortError, TerminalId, TimeMs};

// ---- ErrorKind ---------------------------------------------------------------------------------

#[test]
fn only_timeout_and_unavailable_are_retryable() {
    // Given: mọi loại lỗi, kèm kỳ vọng
    let cases = [
        (ErrorKind::Timeout, true),
        (ErrorKind::Unavailable, true),
        (ErrorKind::Rejected, false),
        (ErrorKind::Unauthorized, false),
        (ErrorKind::InvalidData, false),
        (ErrorKind::NotFound, false),
        (ErrorKind::Conflict, false),
        (ErrorKind::Internal, false),
    ];
    // When / Then
    for (kind, expected) in cases {
        assert_eq!(kind.is_retryable(), expected, "{kind:?}");
    }
}

// ---- PortError ---------------------------------------------------------------------------------

#[test]
fn constructors_set_the_matching_kind() {
    assert_eq!(PortError::timeout("x").kind(), ErrorKind::Timeout);
    assert_eq!(PortError::unavailable("x").kind(), ErrorKind::Unavailable);
    assert_eq!(PortError::rejected("x").kind(), ErrorKind::Rejected);
    assert_eq!(PortError::unauthorized("x").kind(), ErrorKind::Unauthorized);
    assert_eq!(PortError::invalid_data("x").kind(), ErrorKind::InvalidData);
    assert_eq!(PortError::not_found("x").kind(), ErrorKind::NotFound);
    assert_eq!(PortError::conflict("x").kind(), ErrorKind::Conflict);
    assert_eq!(PortError::internal("x").kind(), ErrorKind::Internal);
}

#[test]
fn error_message_and_display_include_kind_and_text() {
    let err = PortError::timeout("no reply from pump 1234");
    assert_eq!(err.message(), "no reply from pump 1234");
    assert_eq!(err.to_string(), "Timeout: no reply from pump 1234");
}

#[test]
fn retryable_follows_kind() {
    assert!(PortError::timeout("x").is_retryable());
    assert!(!PortError::rejected("x").is_retryable());
}

#[test]
fn source_chain_is_preserved() {
    // Given: lỗi gốc từ thư viện bên dưới
    let cause = io::Error::new(io::ErrorKind::TimedOut, "serial read timed out");
    // When
    let err = PortError::timeout("pump read failed").with_source(cause);
    // Then: log có thể đi theo chuỗi nguyên nhân
    let source = err.source().expect("source was attached");
    assert_eq!(source.to_string(), "serial read timed out");
}

#[test]
fn error_without_source_has_none() {
    assert!(PortError::internal("x").source().is_none());
}

// ---- đơn vị ------------------------------------------------------------------------------------

#[test]
fn litres_convert_to_millilitres() {
    assert_eq!(Ml::from_litres(500), Ml(500_000));
}

#[test]
fn litres_conversion_saturates_instead_of_overflowing() {
    assert_eq!(Ml::from_litres(u64::MAX), Ml(u64::MAX));
}

#[test]
fn time_plus_duration_adds_milliseconds() {
    assert_eq!(
        TimeMs(1_000).saturating_add(DurationMs::from_secs(60)),
        TimeMs(61_000)
    );
}

#[test]
fn since_is_elapsed_time_and_never_negative() {
    let start = TimeMs(10_000);
    assert_eq!(TimeMs(70_000).saturating_since(start), DurationMs(60_000));
    // một mốc "trong quá khứ" không làm tràn số
    assert_eq!(TimeMs(5_000).saturating_since(start), DurationMs(0));
}

#[test]
fn time_addition_saturates_at_max() {
    assert_eq!(
        TimeMs(u64::MAX).saturating_add(DurationMs(1)),
        TimeMs(u64::MAX)
    );
}

// ---- định danh ---------------------------------------------------------------------------------

#[test]
fn terminal_id_keeps_its_text() {
    assert_eq!(TerminalId::new("T1").as_str(), "T1");
}
