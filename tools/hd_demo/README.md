# HD graphics demo (not shipped)

Photoscanned CC0 props from Poly Haven (polyhaven.com, CC0) drawn by the renderer's
demo path `crates/gc_render/src/hd.rs` in place of the stylized scenery.

    python3 -I tools/hd_demo/fetch.py rock_moss_set_01 rock_moss_set_02 boulder_01 namaqualand_boulder_02 shrub_02 shrub_04 fern_02 nettle_plant weed_plant_02 grass_medium_02 shrub_sorrel_01
    blender -b -P tools/hd_demo/export_props.py      # decimate, write hd-assets/props.bin
    python3 -I tools/hd_demo/make_textures.py        # 2K colour/normal/ARM sets
    GC_HD=$PWD/hd-assets ./target/release/grubcraft --watch replays/field-1v1.gcr --quality ultra --no-governor

The scripts expect the downloads in hd-src/dl and write hd-assets/ (both untracked).
In the game, `\` switches the HD props on and off live. `GC_CAPTURE=N[,N...]`,
`GC_CAPTURE_DIR`, `GC_CAPTURE_NAME` save frame N of the finished picture to PNG.
