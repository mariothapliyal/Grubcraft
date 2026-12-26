//! Asking the system not to slow the game while others wait on it.

/// While this is held the system doesn't count the game as idle, seen or
/// not. A Mac slows a program whose window is covered or minimised, or whose
/// screen is locked ("App Nap"), and in a match over the network everyone
/// would feel that. The Mac still sleeps when it would have. On other systems
/// it does nothing.
#[derive(Debug)]
pub struct Awake {
    #[cfg(target_os = "macos")]
    _activity: imp::Activity,
}

impl Awake {
    /// Hold it until dropped; `why` is what the system's tools show for it.
    pub fn hold(why: &str) -> Awake {
        #[cfg(not(target_os = "macos"))]
        let _ = why;
        Awake {
            #[cfg(target_os = "macos")]
            _activity: imp::Activity::begin(why),
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    #[derive(Debug)]
    pub struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    // SAFETY: the token is only kept and handed back, its count is atomic, and
    // `NSProcessInfo` may be asked from any thread.
    unsafe impl Send for Activity {}

    impl Activity {
        pub fn begin(why: &str) -> Activity {
            Activity(
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(
                    NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                    &NSString::from_str(why),
                ),
            )
        }
    }

    impl Drop for Activity {
        fn drop(&mut self) {
            // SAFETY: it is what `beginActivityWithOptions:reason:` gave, and
            // it is ended once.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Awake;

    #[test]
    fn two_can_be_held_at_once() {
        let _first = Awake::hold("a match");
        for _ in 0..2 {
            let _second = Awake::hold("another match");
        }
    }
}
