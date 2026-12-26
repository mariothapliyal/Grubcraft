//! The art and sound built into the executable, and the art files that lie
//! beside it ([`files`]).
//!
//! The assembler puts the files there and the compiler only hears where they
//! are. Handed to the compiler as constants (`include_bytes!`), their 400 MB
//! went through every step of it: building the game took 10 GB of memory
//! and most of its time.

use std::arch::global_asm;

pub mod files;

/// What the assembler writes before a file's bytes: how many they are. 16
/// bytes, so that the file starts as aligned as this is, which is how a pack
/// is read in place.
#[repr(C, align(16))]
struct Head {
    len: u64,
    _rest: u64,
}

/// The file after `head`.
///
/// # Safety
/// `head` must be one that [`embed!`] wrote.
unsafe fn file(head: *const Head) -> &'static [u8] {
    // SAFETY: the assembler wrote `len` and that many bytes after it, in
    // the executable's read-only data.
    unsafe { std::slice::from_raw_parts(head.add(1).cast(), (*head).len as usize) }
}

#[cfg(target_vendor = "apple")]
macro_rules! place {
    ($symbol:literal) => {
        concat!(
            ".section __TEXT,__const\n.globl _",
            $symbol,
            "\n.p2align 4\n_",
            $symbol,
            ":"
        )
    };
}
#[cfg(windows)]
macro_rules! place {
    ($symbol:literal) => {
        concat!(
            ".section .rdata,\"dr\"\n.globl ",
            $symbol,
            "\n.p2align 4\n",
            $symbol,
            ":"
        )
    };
}
#[cfg(not(any(target_vendor = "apple", windows)))]
macro_rules! place {
    ($symbol:literal) => {
        concat!(
            ".section .rodata.",
            $symbol,
            ",\"a\",@progbits\n.globl ",
            $symbol,
            "\n.p2align 4\n",
            $symbol,
            ":"
        )
    };
}

/// A function that gives the file at `$path`, which the build script watches
/// and whose folders it writes with `/`, so that Windows' `\` is no escape.
macro_rules! embed {
    ($(#[$doc:meta])* $vis:vis $name:ident, $symbol:literal, $path:expr) => {
        global_asm!(
            place!($symbol),
            ".quad 3f - 2f",
            ".quad 0",
            "2:",
            concat!(".incbin \"", $path, "\""),
            "3:",
            ".text",
            options(raw)
        );

        $(#[$doc])*
        $vis fn $name() -> &'static [u8] {
            unsafe extern "C" {
                #[link_name = $symbol]
                static HEAD: Head;
            }
            // SAFETY: written just above.
            unsafe { file(&raw const HEAD) }
        }
    };
}

/// The soldiers and buildings built into the program: none once the art files
/// beside the game hold newer ones of them all (see `build.rs`).
pub fn models() -> Option<&'static [u8]> {
    #[cfg(built_in_models)]
    return Some(built_in_models());
    #[cfg(not(built_in_models))]
    None
}
#[cfg(all(built_in_models, not(loose_models)))]
embed!(
    /// The soldiers and buildings, joined by the build script.
    built_in_models, "grubcraft_models", env!("JOINED")
);
/// The soldiers and buildings, joined by the build script, mapped from the
/// file it left (a development build: see `LOOSE` there).
#[cfg(all(built_in_models, loose_models))]
fn built_in_models() -> &'static [u8] {
    use std::os::fd::AsRawFd;
    use std::sync::OnceLock;
    unsafe extern "C" {
        fn mmap(at: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, from: i64) -> *mut u8;
    }
    const READ: i32 = 1;
    const PRIVATE: i32 = 2;
    static MODELS: OnceLock<&[u8]> = OnceLock::new();
    MODELS.get_or_init(|| {
        let path = env!("JOINED");
        let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let len = file.metadata().expect("the joined pack's length").len() as usize;
        // SAFETY: a private, read-only map of a whole file, kept for good.
        // The build script never writes to a pack again, only deletes it,
        // which leaves the map as it is.
        unsafe {
            let at = mmap(
                std::ptr::null_mut(),
                len,
                READ,
                PRIVATE,
                file.as_raw_fd(),
                0,
            );
            assert!(
                at.addr() != usize::MAX && !at.is_null(),
                "{path}: mmap failed"
            );
            std::slice::from_raw_parts(at, len)
        }
    })
}
embed!(
    /// The surface detail layered over the models' own.
    pub detail, "grubcraft_detail", concat!(env!("ASSETS"), "/detail.pak")
);
embed!(
    /// The same for the Ultra preset.
    pub detail_ultra, "grubcraft_detail_ultra", concat!(env!("ASSETS"), "/detail-ultra.pak")
);
embed!(
    /// The Ultra ground textures.
    pub terrain_ultra, "grubcraft_terrain_ultra", concat!(env!("ASSETS"), "/terrain-ultra.pak")
);
embed!(
    /// The Ultra rock and bark.
    pub scenery_ultra, "grubcraft_scenery_ultra", concat!(env!("ASSETS"), "/scenery-ultra.pak")
);
embed!(
    /// The trees, rocks and what lies about.
    pub scenery, "grubcraft_scenery", concat!(env!("ASSETS"), "/scenery.pak")
);
embed!(
    /// The sound bank written by `cargo run -p gc_sfx`.
    pub sounds, "grubcraft_sounds", concat!(env!("ASSETS"), "/audio/sounds.gcsnd")
);

embed!(
    /// The real recordings laid over it, packed by `gc_sfx --recorded`.
    pub recorded_sounds, "grubcraft_recorded_sounds",
    concat!(env!("ASSETS"), "/audio/recorded.gcsnd")
);

embed!(
    /// The atlas of unit and building portraits (`gc_artbake --portraits`).
    pub portraits, "grubcraft_portraits", concat!(env!("ASSETS"), "/portraits.png")
);

#[cfg(test)]
mod tests {
    use super::*;

    /// What the assembler embedded is what is on disk, aligned.
    #[test]
    fn the_embedded_files_are_whole() {
        for (file, embedded) in [
            ("detail.pak", detail()),
            ("detail-ultra.pak", detail_ultra()),
            ("terrain-ultra.pak", terrain_ultra()),
            ("scenery-ultra.pak", scenery_ultra()),
            ("scenery.pak", scenery()),
            ("audio/sounds.gcsnd", sounds()),
            ("audio/recorded.gcsnd", recorded_sounds()),
            ("portraits.png", portraits()),
        ] {
            let disk = std::fs::read(concat!(env!("ASSETS"), "/").to_owned() + file).unwrap();
            assert!(embedded == disk, "{file}");
            assert_eq!(embedded.as_ptr().align_offset(16), 0, "{file}");
        }
        // The older models go when the newer ones are released, and not before.
        assert_eq!(models().is_none(), !files::list().is_empty());
        if let Some(models) = models() {
            assert_eq!(models.as_ptr().align_offset(16), 0);
        }
    }
}
