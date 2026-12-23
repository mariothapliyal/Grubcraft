//! The clock on the wall where the player is: a moment's date and time in
//! the system's own time zone.

/// A date and time of day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// The local date and time `secs` after 1970 (UTC), or `None` where the
/// system cannot say.
pub fn local(secs: u64) -> Option<Civil> {
    imp::local(i64::try_from(secs).ok()?)
}

#[cfg(all(unix, target_pointer_width = "64"))]
mod imp {
    use std::ffi::{c_char, c_int, c_long};

    use super::Civil;

    /// `struct tm` as Linux and macOS lay it out.
    #[repr(C)]
    struct Tm {
        sec: c_int,
        min: c_int,
        hour: c_int,
        mday: c_int,
        mon: c_int,
        year: c_int,
        wday: c_int,
        yday: c_int,
        isdst: c_int,
        gmtoff: c_long,
        zone: *const c_char,
    }

    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }

    pub fn local(secs: i64) -> Option<Civil> {
        let mut tm = Tm {
            sec: 0,
            min: 0,
            hour: 0,
            mday: 0,
            mon: 0,
            year: 0,
            wday: 0,
            yday: 0,
            isdst: 0,
            gmtoff: 0,
            zone: std::ptr::null(),
        };
        // SAFETY: both pointers are to live values of the sizes the call
        // expects (time_t is 64 bits here), and it keeps neither.
        let ok = unsafe { !localtime_r(&secs, &mut tm).is_null() };
        ok.then(|| Civil {
            year: tm.year + 1900,
            month: tm.mon as u8 + 1,
            day: tm.mday as u8,
            hour: tm.hour as u8,
            minute: tm.min as u8,
        })
    }
}

#[cfg(windows)]
mod imp {
    use super::Civil;

    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(file: *const u64, out: *mut SystemTime) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const core::ffi::c_void,
            utc: *const SystemTime,
            local: *mut SystemTime,
        ) -> i32;
    }

    pub fn local(secs: i64) -> Option<Civil> {
        // A file time counts 100 ns steps from 1601.
        let file = u64::try_from(secs.checked_add(11_644_473_600)?)
            .ok()?
            .checked_mul(10_000_000)?;
        let mut utc = SystemTime::default();
        let mut at = SystemTime::default();
        // SAFETY: a FILETIME is 64 bits, the other pointers are to live
        // SYSTEMTIMEs, and a null zone means the system's own.
        let ok = unsafe {
            FileTimeToSystemTime(&file, &mut utc) != 0
                && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut at) != 0
        };
        ok.then(|| Civil {
            year: i32::from(at.year),
            month: at.month as u8,
            day: at.day as u8,
            hour: at.hour as u8,
            minute: at.minute as u8,
        })
    }
}

#[cfg(not(any(all(unix, target_pointer_width = "64"), windows)))]
mod imp {
    pub fn local(_secs: i64) -> Option<super::Civil> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_is_within_a_day_of_utc() {
        // 2026-10-15 21:50:07 UTC: no zone is more than 14 hours off.
        let c = local(1_792_101_007).expect("this system knows its time");
        assert_eq!((c.year, c.month), (2026, 10));
        assert!((15..=16).contains(&c.day), "{c:?}");
    }
}
