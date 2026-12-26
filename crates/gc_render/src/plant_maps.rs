//! The maps of the realistic look's scenery on the GPU, all of them at once:
//! any tree may stand beside any other, and `plants.wgsl` finds a plant's own
//! by its material.

use gc_assets::detail::{blocks_per_layer, mips_of};
use gc_assets::material::{CUTOUT, GLASS, HALF_GLOW, MaterialRecord, SHADED};
use gc_assets::model::{MAX_MATERIALS, Models, TEXTURE_SIZE};

use crate::detail::upload_bc7_layers_from;
use crate::upload::Uploader;

/// Texels a side of the arrays the materials' maps lie in. A material goes in
/// the array of its own size; one bigger than the last goes in that without
/// its largest mips.
const BANK_SIDES: [u32; 3] = [TEXTURE_SIZE, 1024, 2048];
/// Each array's first binding (its layers as sRGB, the next as linear).
const BANK_BINDINGS: [u32; 3] = [1, 18, 20];
/// The binding of the maps' sampler.
const SAMPLER: u32 = 3;
/// The binding of the materials' table (`material_table` in plants.wgsl).
const TABLE: u32 = 22;

/// The array a material of `side` texels a side goes in.
fn bank_of(side: u32) -> usize {
    let fits = BANK_SIDES.iter().position(|&s| side <= s);
    fits.unwrap_or(BANK_SIDES.len() - 1)
}

/// A material's entry in the table: its first layer in its array (bits 0 to
/// 11), the array (12 and 13), its flags (16 on) and the seasons it has a
/// look for (19 on).
fn table_entry(bank: usize, first: u32, r: &MaterialRecord) -> u32 {
    first
        | (bank as u32) << 12
        | u32::from(r.flags & (CUTOUT | SHADED | GLASS)) << 16
        | u32::from(r.seasons) << 19
}

/// The layout of the group [`upload`] makes.
pub(crate) fn layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let maps = wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: wgpu::TextureViewDimension::D2Array,
        multisampled: false,
    };
    let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
    let table = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let mut entries = vec![
        entry(SAMPLER, fragment, sampler),
        entry(TABLE, wgpu::ShaderStages::VERTEX, table),
    ];
    let banks = BANK_BINDINGS.iter().flat_map(|&at| [at, at + 1]);
    entries.extend(banks.map(|at| entry(at, fragment, maps)));
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("plant maps"),
        entries: &entries,
    })
}

/// Upload every map of `m` with its mips (BC7), but for the `halved` largest
/// of each: their group, and the bytes they take. An array nothing goes in is
/// a single blank texel, since the binding must exist.
pub(crate) fn upload(
    up: &mut Uploader<'_>,
    layout: &wgpu::BindGroupLayout,
    m: &Models<'_>,
    halved: u8,
) -> Result<(wgpu::BindGroup, u64), String> {
    let materials: Vec<MaterialRecord> = (0..m.materials()).map(|n| m.material(n)).collect();
    // No pack has one yet; its half-size layer needs an array of its own.
    if materials.iter().any(|r| r.flags & HALF_GLOW != 0) {
        return Err("a glow layer of half size is not drawn yet".into());
    }
    let mut table = [0u32; MAX_MATERIALS];
    let mut layers = [0; BANK_SIDES.len()];
    let mut first = Vec::with_capacity(materials.len());
    for (r, entry) in materials.iter().zip(&mut table) {
        let bank = bank_of(r.side);
        *entry = table_entry(bank, layers[bank], r);
        first.push(layers[bank]);
        layers[bank] += r.layers() as u32;
    }
    let arrays: [wgpu::Texture; BANK_SIDES.len()] = std::array::from_fn(|k| {
        let (format, side) = match layers[k] {
            0 => (wgpu::TextureFormat::Rgba8Unorm, 1),
            _ => (wgpu::TextureFormat::Bc7RgbaUnorm, BANK_SIDES[k] >> halved),
        };
        up.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("plant maps"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers[k].max(1),
            },
            mip_level_count: if side == 1 { 1 } else { mips_of(side) },
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[format.add_srgb_suffix()],
        })
    });
    for (r, at) in materials.iter().zip(first) {
        let bank = bank_of(r.side);
        let side = r.side.min(BANK_SIDES[bank]) >> halved;
        let skip = blocks_per_layer(r.side) - blocks_per_layer(side);
        for layer in 0..r.layers() {
            let blocks = &m.textures[r.layer(layer)][skip..];
            let to = at + layer as u32;
            upload_bc7_layers_from(up, &arrays[bank], blocks, side, mips_of(side), to);
        }
    }
    let buffer = up.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("plant materials"),
        size: size_of_val(&table) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    up.write(&buffer, 0, bytemuck::cast_slice(&table));
    let sampler = up.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("plant maps"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 4,
        ..Default::default()
    });
    let views = arrays.each_ref().map(|t| {
        [t.format().add_srgb_suffix(), t.format()].map(|format| {
            t.create_view(&wgpu::TextureViewDescriptor {
                format: Some(format),
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        })
    });
    let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    let mut entries = vec![
        entry(SAMPLER, wgpu::BindingResource::Sampler(&sampler)),
        entry(TABLE, buffer.as_entire_binding()),
    ];
    for (views, at) in views.iter().zip(BANK_BINDINGS) {
        let views = (at..).zip(views);
        entries.extend(views.map(|(at, v)| entry(at, wgpu::BindingResource::TextureView(v))));
    }
    let group = up.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("plant maps"),
        layout,
        entries: &entries,
    });
    Ok((group, size_of_val(m.textures) as u64 >> (2 * halved)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_goes_in_the_array_of_its_size() {
        assert_eq!([512, 1024, 2048, 4096].map(bank_of), [0, 1, 2, 2]);
        // The most layers a GPU gives an array fit the entry's twelve bits.
        let r = MaterialRecord {
            first_block: 0,
            side: 2048,
            seasons: 0b11000,
            flags: 5,
        };
        assert_eq!(
            table_entry(2, 2047, &r),
            2047 | 2 << 12 | 5 << 16 | 0b11 << 22
        );
    }
}
