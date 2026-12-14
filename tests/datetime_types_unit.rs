use mux_runtime::datetime_types::*;
use mux_runtime::refcount::{mux_rc_alloc, mux_rc_dec};
use mux_runtime::result::{mux_result_data, mux_result_is_ok};
use mux_runtime::Value;

fn string(value: &str) -> *mut Value {
    mux_rc_alloc(Value::String(value.to_string()))
}

unsafe fn ok_data(result: *mut Value) -> *mut Value {
    assert!(
        mux_result_is_ok(result),
        "expected Ok result: {:?}",
        &*result
    );
    let data = mux_result_data(result);
    assert!(mux_rc_dec(result));
    data
}

#[test]
fn date_and_period_preserve_calendar_rules() {
    unsafe {
        let date = ok_data(mux_datetime_date_from_parts(2024, 2, 29));
        assert_eq!(mux_datetime_date_year(date), 2024);
        assert_eq!(mux_datetime_date_month(date), 2);
        assert_eq!(mux_datetime_date_day(date), 29);
        let rendered = mux_datetime_date_to_string(date);
        assert!(matches!(&*rendered, Value::String(value) if value == "2024-02-29"));
        assert!(mux_rc_dec(rendered));

        let period = ok_data(mux_datetime_period_from_parts(0, 1, 0));
        let shifted = ok_data(mux_datetime_period_add_to_date(period, date));
        let rendered = mux_datetime_date_to_string(shifted);
        assert!(matches!(&*rendered, Value::String(value) if value == "2024-03-29"));
        assert!(mux_rc_dec(rendered));

        let input = string("2024-12-31");
        let parsed = ok_data(mux_datetime_date_parse(input));
        assert_eq!(mux_datetime_date_weekday(parsed), 2);
        assert!(mux_rc_dec(input));
        assert!(mux_rc_dec(parsed));
        assert!(mux_rc_dec(shifted));
        assert!(mux_rc_dec(period));
        assert!(mux_rc_dec(date));
    }
}

#[test]
fn time_datetime_and_duration_are_checked() {
    unsafe {
        let time = ok_data(mux_datetime_time_from_parts(12, 34, 56, 123_000_000));
        assert_eq!(mux_datetime_time_hour(time), 12);
        assert_eq!(mux_datetime_time_nanosecond(time), 123_000_000);
        let date = ok_data(mux_datetime_date_from_parts(2025, 1, 2));
        let datetime = ok_data(mux_datetime_datetime_from_date_time(date, time));
        let rendered = mux_datetime_datetime_to_string(datetime);
        assert!(matches!(&*rendered, Value::String(value) if value == "2025-01-02T12:34:56.123Z"));
        assert!(mux_rc_dec(rendered));
        let duration = ok_data(mux_datetime_duration_from_millis(1500));
        let total = ok_data(mux_datetime_duration_to_nanos(duration));
        assert!(matches!(&*total, Value::Int(1_500_000_000)));
        assert!(mux_rc_dec(total));
        let advanced = ok_data(mux_datetime_datetime_add_duration(datetime, duration));
        let seconds = ok_data(mux_datetime_datetime_unix_seconds(advanced));
        assert!(matches!(&*seconds, Value::Int(1_735_821_297)));
        assert!(mux_rc_dec(seconds));
        assert!(mux_rc_dec(advanced));
        assert!(mux_rc_dec(duration));
        assert!(mux_rc_dec(datetime));
        assert!(mux_rc_dec(date));
        assert!(mux_rc_dec(time));
    }
}

#[test]
fn instants_support_signed_differences() {
    unsafe {
        let start = ok_data(mux_datetime_instant_from_unix_nanos(1_000));
        let duration = ok_data(mux_datetime_duration_from_nanos(250));
        let end = ok_data(mux_datetime_instant_add_duration(start, duration));
        let difference = ok_data(mux_datetime_instant_duration_since(end, start));
        let nanos = ok_data(mux_datetime_duration_to_nanos(difference));
        assert!(matches!(&*nanos, Value::Int(250)));
        assert!(mux_rc_dec(nanos));
        assert!(mux_rc_dec(difference));
        assert!(mux_rc_dec(end));
        assert!(mux_rc_dec(duration));
        assert!(mux_rc_dec(start));
    }
}

#[cfg(feature = "chrono-tz")]
#[test]
fn zoned_datetimes_report_dst_resolution_without_silent_choices() {
    unsafe {
        let zone = string("America/New_York");

        let date = ok_data(mux_datetime_date_from_parts(2024, 1, 15));
        let time = ok_data(mux_datetime_time_from_parts(12, 0, 0, 0));
        let unique = ok_data(mux_datetime_zoned_datetime_resolve_local(date, time, zone));
        let kind = mux_datetime_local_resolution_kind(unique);
        assert!(matches!(&*kind, Value::String(value) if value == "unique"));
        assert!(mux_rc_dec(kind));
        let earlier = mux_datetime_local_resolution_earlier(unique);
        assert!(matches!(&*earlier, Value::Optional(Some(_))));
        assert!(mux_rc_dec(earlier));
        let later = mux_datetime_local_resolution_later(unique);
        assert!(matches!(&*later, Value::Optional(None)));
        assert!(mux_rc_dec(later));
        assert!(mux_rc_dec(unique));
        assert!(mux_rc_dec(date));
        assert!(mux_rc_dec(time));

        let date = ok_data(mux_datetime_date_from_parts(2024, 1, 15));
        let time = ok_data(mux_datetime_time_from_parts(12, 0, 0, 0));
        let zoned = ok_data(mux_datetime_zoned_datetime_from_local(date, time, zone));
        let offset = ok_data(mux_datetime_zoned_datetime_offset_seconds(zoned));
        assert!(matches!(&*offset, Value::Int(-18_000)));
        assert!(mux_rc_dec(offset));
        assert!(mux_rc_dec(zoned));
        assert!(mux_rc_dec(date));
        assert!(mux_rc_dec(time));

        let date = ok_data(mux_datetime_date_from_parts(2024, 11, 3));
        let time = ok_data(mux_datetime_time_from_parts(1, 30, 0, 0));
        let ambiguous = ok_data(mux_datetime_zoned_datetime_resolve_local(date, time, zone));
        let kind = mux_datetime_local_resolution_kind(ambiguous);
        assert!(matches!(&*kind, Value::String(value) if value == "ambiguous"));
        assert!(mux_rc_dec(kind));
        let earlier = mux_datetime_local_resolution_earlier(ambiguous);
        let later = mux_datetime_local_resolution_later(ambiguous);
        assert!(matches!(&*earlier, Value::Optional(Some(_))));
        assert!(matches!(&*later, Value::Optional(Some(_))));
        assert!(mux_rc_dec(earlier));
        assert!(mux_rc_dec(later));
        assert!(mux_rc_dec(ambiguous));
        let rejected = mux_datetime_zoned_datetime_from_local(date, time, zone);
        assert!(!mux_result_is_ok(rejected));
        assert!(mux_rc_dec(rejected));
        assert!(mux_rc_dec(date));
        assert!(mux_rc_dec(time));

        let date = ok_data(mux_datetime_date_from_parts(2024, 3, 10));
        let time = ok_data(mux_datetime_time_from_parts(2, 30, 0, 0));
        let nonexistent = ok_data(mux_datetime_zoned_datetime_resolve_local(date, time, zone));
        let kind = mux_datetime_local_resolution_kind(nonexistent);
        assert!(matches!(&*kind, Value::String(value) if value == "nonexistent"));
        assert!(mux_rc_dec(kind));
        let earlier = mux_datetime_local_resolution_earlier(nonexistent);
        let later = mux_datetime_local_resolution_later(nonexistent);
        assert!(matches!(&*earlier, Value::Optional(None)));
        assert!(matches!(&*later, Value::Optional(None)));
        assert!(mux_rc_dec(earlier));
        assert!(mux_rc_dec(later));
        assert!(mux_rc_dec(nonexistent));

        let instant = ok_data(mux_datetime_instant_from_unix_nanos(
            1_704_067_200_000_000_000,
        ));
        let zoned = ok_data(mux_datetime_zoned_datetime_from_instant(instant, zone));
        let rendered = mux_datetime_zoned_datetime_to_string(zoned);
        assert!(
            matches!(&*rendered, Value::String(value) if value.ends_with("[America/New_York]"))
        );
        let parsed = ok_data(mux_datetime_zoned_datetime_parse(rendered));
        let parsed_zone = mux_datetime_zoned_datetime_zone(parsed);
        assert!(matches!(&*parsed_zone, Value::String(value) if value == "America/New_York"));
        assert!(mux_rc_dec(parsed_zone));
        assert!(mux_rc_dec(parsed));
        assert!(mux_rc_dec(rendered));
        let zone_value = mux_datetime_zoned_datetime_zone(zoned);
        assert!(matches!(&*zone_value, Value::String(value) if value == "America/New_York"));
        assert!(mux_rc_dec(zone_value));
        assert!(mux_rc_dec(zoned));
        assert!(mux_rc_dec(instant));
        assert!(mux_rc_dec(date));
        assert!(mux_rc_dec(time));
        assert!(mux_rc_dec(zone));
    }
}

#[test]
fn datetime_preserves_negative_fractional_timestamps_and_precision() {
    unsafe {
        let datetime = ok_data(mux_datetime_datetime_from_timestamp(-1, 500_000_000));
        let seconds = ok_data(mux_datetime_datetime_unix_seconds(datetime));
        assert!(matches!(&*seconds, Value::Int(-1)));
        let nanos = ok_data(mux_datetime_datetime_unix_nanos(datetime));
        assert!(matches!(&*nanos, Value::Int(-500_000_000)));
        let rendered = mux_datetime_datetime_to_string(datetime);
        assert!(matches!(&*rendered, Value::String(value) if value == "1969-12-31T23:59:59.500Z"));
        for value in [rendered, nanos, seconds, datetime] {
            assert!(mux_rc_dec(value));
        }
    }
}

#[test]
fn datetime_pattern_parsing_respects_offsets_and_defaults_to_utc() {
    unsafe {
        for (input, format) in [
            ("2025-01-02 12:34:56", "%Y-%m-%d %H:%M:%S"),
            ("2025-01-02 14:34:56 +0200", "%Y-%m-%d %H:%M:%S %z"),
        ] {
            let input = string(input);
            let format = string(format);
            let datetime = ok_data(mux_datetime_datetime_parse_pattern(input, format));
            let rendered = mux_datetime_datetime_to_string(datetime);
            assert!(matches!(&*rendered, Value::String(value) if value == "2025-01-02T12:34:56Z"));
            for value in [rendered, datetime, format, input] {
                assert!(mux_rc_dec(value));
            }
        }
    }
}

#[test]
fn date_arithmetic_rejects_overflow_and_clamps_calendar_months() {
    unsafe {
        let date = ok_data(mux_datetime_date_from_parts(2024, 1, 31));
        let period = ok_data(mux_datetime_period_from_parts(0, 1, 0));
        let shifted = ok_data(mux_datetime_period_add_to_date(period, date));
        assert_eq!(mux_datetime_date_month(shifted), 2);
        assert_eq!(mux_datetime_date_day(shifted), 29);
        let overflow = mux_datetime_date_add_days(date, i64::MAX);
        assert!(!mux_result_is_ok(overflow));
        for value in [overflow, shifted, period, date] {
            assert!(mux_rc_dec(value));
        }
    }
}

#[cfg(feature = "chrono-tz")]
#[test]
fn zoned_datetime_rendering_preserves_utc_and_fractional_precision() {
    unsafe {
        for input in [
            "1970-01-01T00:00:00Z[UTC]",
            "2024-01-15T12:00:00.500-05:00[America/New_York]",
        ] {
            let source = string(input);
            let parsed = ok_data(mux_datetime_zoned_datetime_parse(source));
            let rendered = mux_datetime_zoned_datetime_to_string(parsed);
            assert!(matches!(&*rendered, Value::String(value) if value == input));
            for value in [rendered, parsed, source] {
                assert!(mux_rc_dec(value));
            }
        }
    }
}

#[test]
fn time_rendering_keeps_millisecond_microsecond_and_nanosecond_precision() {
    unsafe {
        for (nanos, expected) in [
            (0, "12:00:00"),
            (100_000_000, "12:00:00.100"),
            (100_100_000, "12:00:00.100100"),
            (100_100_001, "12:00:00.100100001"),
        ] {
            let time = ok_data(mux_datetime_time_from_parts(12, 0, 0, nanos));
            let rendered = mux_datetime_time_to_string(time);
            assert!(matches!(&*rendered, Value::String(value) if value == expected));
            assert!(mux_rc_dec(rendered));
            assert!(mux_rc_dec(time));
        }
    }
}

#[test]
fn date_roundtrips_negative_years() {
    unsafe {
        for year in [-9999, -1, 0, 2024, 9999] {
            let date = ok_data(mux_datetime_date_from_parts(year, 1, 2));
            let rendered = mux_datetime_date_to_string(date);
            let parsed = ok_data(mux_datetime_date_parse(rendered));
            assert_eq!(mux_datetime_date_year(parsed), year);
            assert_eq!(mux_datetime_date_month(parsed), 1);
            assert_eq!(mux_datetime_date_day(parsed), 2);
            for value in [parsed, rendered, date] {
                assert!(mux_rc_dec(value));
            }
        }
    }
}

#[test]
fn datetime_formatting_preserves_utc_and_composite_directives() {
    unsafe {
        let source = string("2025-01-02T12:34:56.100Z");
        let datetime = ok_data(mux_datetime_datetime_parse(source));
        for (pattern, expected) in [
            ("%Z", "UTC"),
            ("%+", "2025-01-02T12:34:56.100+00:00"),
            ("%f", "100000000"),
            ("%.f", ".100"),
            ("%%+", "%+"),
        ] {
            let pattern = string(pattern);
            let formatted = ok_data(mux_datetime_datetime_format(datetime, pattern));
            assert!(matches!(&*formatted, Value::String(value) if value == expected));
            assert!(mux_rc_dec(formatted));
            assert!(mux_rc_dec(pattern));
        }
        let pattern = string("%+");
        let parsed = ok_data(mux_datetime_datetime_parse_pattern(source, pattern));
        let rendered = mux_datetime_datetime_to_string(parsed);
        assert!(matches!(&*rendered, Value::String(value) if value == "2025-01-02T12:34:56.100Z"));
        for value in [rendered, parsed, pattern, datetime, source] {
            assert!(mux_rc_dec(value));
        }
    }
}
