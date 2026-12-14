use crate::refcount::mux_rc_alloc;
use crate::Value;
use jiff::{
    fmt::strtime,
    tz::{Offset, TimeZone},
    Timestamp, Zoned,
};
use std::ffi::CStr;
use std::os::raw::c_char;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn dt_ok(val: Value) -> *mut Value {
    mux_rc_alloc(Value::Result(Ok(Box::new(val))))
}

fn dt_err(msg: String) -> *mut Value {
    crate::std::datetime_result_err(msg)
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_now() -> *mut Value {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => {
            let Ok(seconds) = i64::try_from(duration.as_secs()) else {
                return dt_err("Current time exceeds the supported timestamp range".to_string());
            };
            dt_ok(Value::Int(seconds))
        }
        Err(e) => dt_err(format!("Failed to get current time: {e}")),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_now_millis() -> *mut Value {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => {
            let Ok(millis) = i64::try_from(duration.as_millis()) else {
                return dt_err("Current time exceeds the supported timestamp range".to_string());
            };
            dt_ok(Value::Int(millis))
        }
        Err(e) => dt_err(format!("Failed to get current time: {e}")),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_now_micros() -> *mut Value {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => match i64::try_from(duration.as_micros()) {
            Ok(micros) => dt_ok(Value::Int(micros)),
            Err(_) => dt_err("Current time exceeds the supported timestamp range".to_string()),
        },
        Err(e) => dt_err(format!("Failed to get current time: {e}")),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_now_nanos() -> *mut Value {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => match i64::try_from(duration.as_nanos()) {
            Ok(nanos) => dt_ok(Value::Int(nanos)),
            Err(_) => dt_err("Current time exceeds the supported timestamp range".to_string()),
        },
        Err(e) => dt_err(format!("Failed to get current time: {e}")),
    }
}

fn timestamp_to_datetime(timestamp: i64) -> Option<Zoned> {
    Timestamp::from_second(timestamp)
        .ok()
        .map(|value| value.to_zoned(TimeZone::UTC))
}

pub(crate) fn parse_rfc3339(input: &str) -> Result<Timestamp, String> {
    let invalid = || {
        "expected a timestamp with seconds, an optional decimal fraction, and a minute-precision UTC offset".to_string()
    };
    let Some((date, time)) = input.split_once(['T', 't', ' ']) else {
        return Err(invalid());
    };
    let Some((year_month, day)) = date.rsplit_once('-') else {
        return Err(invalid());
    };
    let Some((year, month)) = year_month.rsplit_once('-') else {
        return Err(invalid());
    };
    let valid_year = match year.as_bytes() {
        [b'+' | b'-', digits @ ..] => digits.len() == 6 && digits.iter().all(u8::is_ascii_digit),
        digits => digits.len() == 4 && digits.iter().all(u8::is_ascii_digit),
    };
    if !valid_year
        || month.len() != 2
        || day.len() != 2
        || !month
            .bytes()
            .chain(day.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return Err(invalid());
    }
    let [h1, h2, b':', m1, m2, b':', s1, s2, suffix @ ..] = time.as_bytes() else {
        return Err(invalid());
    };
    if ![h1, h2, m1, m2, s1, s2]
        .iter()
        .all(|byte| byte.is_ascii_digit())
    {
        return Err(invalid());
    }
    if (*s1, *s2) == (b'6', b'0') {
        return Err("leap seconds are not supported".to_string());
    }
    let offset = match suffix {
        [b'.', rest @ ..] => {
            let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
            if digits == 0 {
                return Err(invalid());
            }
            rest.get(digits..).ok_or_else(invalid)?
        }
        rest => rest,
    };
    let valid_offset = match offset {
        [b'Z' | b'z'] => true,
        [b'+' | b'-', h1, h2, b':', m1, m2] => {
            [h1, h2, m1, m2].iter().all(|byte| byte.is_ascii_digit())
        }
        _ => false,
    };
    if !valid_offset {
        return Err(invalid());
    }
    input
        .parse::<Timestamp>()
        .map_err(|error| error.to_string())
}

fn strftime_pattern(pattern: &str, precision: Option<usize>) -> String {
    let mut expanded = String::new();
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            expanded.push(ch);
            continue;
        }
        expanded.push('%');
        match chars.next() {
            Some('+') => {
                expanded.push_str("Y-%m-%dT%H:%M:%S");
                match precision {
                    Some(0) => {}
                    Some(digits) => expanded.push_str(&format!("%.{digits}f")),
                    None => expanded.push_str("%.f"),
                }
                expanded.push_str("%:z");
            }
            Some('f') if precision.is_some() => expanded.push_str("9f"),
            Some('.') if chars.peek() == Some(&'f') && precision.is_some() => {
                chars.next();
                match precision {
                    Some(0) => {
                        expanded.pop();
                    }
                    Some(digits) => expanded.push_str(&format!(".{digits}f")),
                    None => {}
                }
            }
            Some(ch) => expanded.push(ch),
            None => {}
        }
    }
    expanded
}

pub(crate) fn format_pattern(
    pattern: &str,
    value: impl Into<strtime::BrokenDownTime>,
) -> Result<String, String> {
    let value = value.into();
    let precision = fractional_precision(value.subsec_nanosecond().unwrap_or(0));
    strtime::format(strftime_pattern(pattern, Some(precision)), value)
        .map_err(|error| error.to_string())
}

pub(crate) fn parse_pattern(input: &str, pattern: &str) -> Result<Timestamp, String> {
    if pattern == "%+" {
        return parse_rfc3339(input);
    }
    let mut parsed = strtime::parse(strftime_pattern(pattern, None), input)
        .map_err(|error| error.to_string())?;
    if parsed.second() == Some(60) {
        return Err("leap seconds are not supported".to_string());
    }
    if parsed.offset().is_none() {
        parsed.set_offset(Some(Offset::UTC));
    }
    parsed.to_timestamp().map_err(|error| error.to_string())
}

pub(crate) fn timestamp_seconds(value: Timestamp) -> i64 {
    value.as_nanosecond().div_euclid(1_000_000_000) as i64
}

pub(crate) fn fractional_precision(nanos: i32) -> usize {
    if nanos == 0 {
        0
    } else if nanos % 1_000_000 == 0 {
        3
    } else if nanos % 1_000 == 0 {
        6
    } else {
        9
    }
}

pub(crate) fn format_timestamp(value: Timestamp, offset: Offset) -> String {
    let precision = fractional_precision(value.subsec_nanosecond());
    if offset.is_zero() {
        format!("{value:.precision$}")
    } else {
        format!(
            "{value:.precision$}",
            value = value.display_with_offset(offset)
        )
    }
}

fn read_pattern(pattern: *const c_char) -> Result<String, String> {
    if pattern.is_null() {
        return Err("Format pattern cannot be null".to_string());
    }

    let bytes = unsafe { CStr::from_ptr(pattern) }.to_bytes();
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| "Format pattern must be valid UTF-8".to_string())
}

fn datetime_field(timestamp: i64, get_field: impl FnOnce(&Zoned) -> i64) -> *mut Value {
    match timestamp_to_datetime(timestamp) {
        Some(dt) => dt_ok(Value::Int(get_field(&dt))),
        None => dt_err(format!("Invalid timestamp: {timestamp}")),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_year(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.year()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_month(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.month()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_day(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.day()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_hour(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.hour()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_minute(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.minute()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_second(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| i64::from(dt.second()))
}

#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_weekday(timestamp: i64) -> *mut Value {
    datetime_field(timestamp, |dt| {
        i64::from(dt.weekday().to_sunday_zero_offset())
    })
}

#[unsafe(no_mangle)]
/// Formats a UTC timestamp with a C-string pattern.
///
/// # Safety
///
/// `pattern` may be null, which returns a result error; otherwise it must be a
/// valid NUL-terminated C string readable for the duration of this call.
pub unsafe extern "C" fn mux_datetime_format(timestamp: i64, pattern: *const c_char) -> *mut Value {
    let pattern = match read_pattern(pattern) {
        Ok(p) => p,
        Err(msg) => return dt_err(msg),
    };

    match timestamp_to_datetime(timestamp) {
        Some(dt) => match format_pattern(&pattern, &dt) {
            Ok(formatted) => dt_ok(Value::String(formatted)),
            Err(error) => dt_err(format!("Invalid datetime format: {error}")),
        },
        None => dt_err(format!("Invalid timestamp: {timestamp}")),
    }
}

#[unsafe(no_mangle)]
/// Formats a timestamp in the local timezone with a C-string pattern.
///
/// # Safety
///
/// `pattern` may be null, which returns a result error; otherwise it must be a
/// valid NUL-terminated C string readable for the duration of this call.
pub unsafe extern "C" fn mux_datetime_format_local(
    timestamp: i64,
    pattern: *const c_char,
) -> *mut Value {
    let pattern = match read_pattern(pattern) {
        Ok(p) => p,
        Err(msg) => return dt_err(msg),
    };

    match timestamp_to_datetime(timestamp) {
        Some(dt) => {
            let zone = match TimeZone::try_system() {
                Ok(zone) => zone,
                Err(error) => return dt_err(format!("Cannot determine local timezone: {error}")),
            };
            match format_pattern(&pattern, &dt.timestamp().to_zoned(zone)) {
                Ok(formatted) => dt_ok(Value::String(formatted)),
                Err(error) => dt_err(format!("Invalid datetime format: {error}")),
            }
        }
        None => dt_err(format!("Invalid timestamp: {timestamp}")),
    }
}

/// Parse an RFC 3339 timestamp and return Unix seconds.
///
/// # Safety
/// `input` must be null or a valid NUL-terminated string for the duration of
/// the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mux_datetime_parse_timestamp(input: *const c_char) -> *mut Value {
    if input.is_null() {
        return dt_err("RFC 3339 input cannot be null".to_string());
    }
    let Ok(text) = std::str::from_utf8(unsafe { CStr::from_ptr(input) }.to_bytes()) else {
        return dt_err("RFC 3339 input must be valid UTF-8".to_string());
    };
    match parse_rfc3339(text) {
        Ok(parsed) => dt_ok(Value::Int(timestamp_seconds(parsed))),
        Err(error) => dt_err(format!("Invalid RFC 3339 timestamp: {error}")),
    }
}

/// Parse an HTTP-date in IMF-fixdate, RFC 850, or asctime form and return Unix
/// seconds. HTTP dates are always interpreted as UTC.
///
/// # Safety
/// `input` must be null or point to a valid NUL-terminated string for the
/// duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mux_datetime_parse_http_date(input: *const c_char) -> *mut Value {
    if input.is_null() {
        return dt_err("HTTP date cannot be null".to_string());
    }
    let Ok(text) = std::str::from_utf8(unsafe { CStr::from_ptr(input) }.to_bytes()) else {
        return dt_err("HTTP date must be valid UTF-8".to_string());
    };
    let parsed = [
        "%a, %d %b %Y %H:%M:%S GMT",
        "%A, %d-%b-%y %H:%M:%S GMT",
        "%a %b %e %H:%M:%S %Y GMT",
        "%a %b %e %H:%M:%S %Y",
    ]
    .into_iter()
    .find_map(|pattern| parse_pattern(text, pattern).ok());
    match parsed {
        Some(value) => dt_ok(Value::Int(value.as_second())),
        None => dt_err("Invalid HTTP date".to_string()),
    }
}

/// Format Unix seconds as an RFC 3339 UTC timestamp.
#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_format_timestamp(timestamp: i64) -> *mut Value {
    match timestamp_to_datetime(timestamp) {
        Some(dt) => dt_ok(Value::String(format_timestamp(dt.timestamp(), Offset::UTC))),
        None => dt_err(format!("Invalid timestamp: {timestamp}")),
    }
}

/// Format Unix seconds using the canonical IMF-fixdate HTTP representation.
#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_format_http_date(timestamp: i64) -> *mut Value {
    match timestamp_to_datetime(timestamp) {
        Some(dt) => dt_ok(Value::String(
            dt.strftime("%a, %d %b %Y %H:%M:%S GMT").to_string(),
        )),
        None => dt_err(format!("Invalid timestamp: {timestamp}")),
    }
}

/// Sleep for the specified number of seconds.
/// Blocks the executing thread. For async/parallel use cases, consider using the `sync` module.
/// Returns error if seconds is negative.
#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_sleep(seconds: i64) -> *mut Value {
    if seconds < 0 {
        return dt_err("Sleep duration cannot be negative".to_string());
    }
    thread::sleep(Duration::from_secs(seconds.unsigned_abs()));
    dt_ok(Value::Unit)
}

/// Sleep for the specified number of milliseconds.
/// Blocks the executing thread. For async/parallel use cases, consider using the `sync` module.
/// Returns error if milliseconds is negative.
#[unsafe(no_mangle)]
pub extern "C" fn mux_datetime_sleep_millis(milliseconds: i64) -> *mut Value {
    if milliseconds < 0 {
        return dt_err("Sleep duration cannot be negative".to_string());
    }
    thread::sleep(Duration::from_millis(milliseconds.unsigned_abs()));
    dt_ok(Value::Unit)
}
