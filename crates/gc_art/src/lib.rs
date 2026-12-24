//! The art and sound built into the executable.
//!
//! The assembler puts the files there and the compiler only hears where they
//! are. Handed to the compiler as constants (`include_bytes!`), their 400 MB
//! went through every step of it: building the game took 10 GB of memory
//! and most of its time.

use std::arch::global_asm;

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
    ($(#[$doc:meta])* $name:ident, $symbol:literal, $path:expr) => {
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
        pub fn $name() -> &'static [u8] {
            unsafe extern "C" {
                #[link_name = $symbol]
                static HEAD: Head;
            }
            // SAFETY: written just above.
            unsafe { file(&raw const HEAD) }
        }
    };
}

embed!(
    /// The soldiers and buildings, joined by the build script.
    models, "grubcraft_models", env!("JOINED")
);
embed!(
    /// The surface detail layered over the models' own.
    detail, "grubcraft_detail", concat!(env!("ASSETS"), "/detail.pak")
);
embed!(
    /// The same for the Ultra preset.
    detail_ultra, "grubcraft_detail_ultra", concat!(env!("ASSETS"), "/detail-ultra.pak")
);
embed!(
    /// The Ultra ground textures.
    terrain_ultra, "grubcraft_terrain_ultra", concat!(env!("ASSETS"), "/terrain-ultra.pak")
);
embed!(
    /// The Ultra rock and bark.
    scenery_ultra, "grubcraft_scenery_ultra", concat!(env!("ASSETS"), "/scenery-ultra.pak")
);
embed!(
    /// The ground of each faction's land, or nothing where the revamp's packs
    /// are not to hand.
    faction_ground, "grubcraft_faction_ground", env!("FACTION_GROUND")
);
embed!(
    /// The trees, rocks and what lies about.
    scenery, "grubcraft_scenery", concat!(env!("ASSETS"), "/scenery.pak")
);
embed!(
    /// The revamp's trees, bushes, grass and rocks (a model pack), if they
    /// are there: else nothing.
    plants, "grubcraft_plants", env!("PLANTS")
);
embed!(
    /// The sound bank written by `cargo run -p gc_sfx`.
    sounds, "grubcraft_sounds", concat!(env!("ASSETS"), "/audio/sounds.gcsnd")
);

embed!(
    /// The atlas of unit and building portraits (`gc_artbake --portraits`).
    portraits, "grubcraft_portraits", concat!(env!("ASSETS"), "/portraits.png")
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
            ("portraits.png", portraits()),
        ] {
            let disk = std::fs::read(concat!(env!("ASSETS"), "/").to_owned() + file).unwrap();
            assert!(embedded == disk, "{file}");
            assert_eq!(embedded.as_ptr().align_offset(16), 0, "{file}");
        }
        assert_eq!(models().as_ptr().align_offset(16), 0);
    }
}
