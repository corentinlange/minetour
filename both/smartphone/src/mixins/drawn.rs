fn phone_view_drawn(view: &mut WorldViewDrawn<'_>) {
    // The buffer the view is copied into, its size and format, the bytes of
    // a row, and where its mapping is: 0 free, 1 copied, 2 mapping, 3 mapped,
    // 4 failed.
    type Pending = (
        wgpu::Buffer,
        [u32; 2],
        u8,
        u32,
        ::std::sync::Arc<::std::sync::atomic::AtomicU8>,
    );
    use ::std::sync::atomic::Ordering::SeqCst;
    if view.id != ::smartphone::capture::VIEW_ID {
        return;
    }
    let mut slot = ::smartphone::capture::gpu();
    if let Some(copy) = slot.as_mut().and_then(|b| b.downcast_mut::<Pending>()) {
        match copy.4.load(SeqCst) {
            1 => {
                // Copied last frame, which is submitted now.
                let state = copy.4.clone();
                copy.4.store(2, SeqCst);
                copy.0.map_async(wgpu::MapMode::Read, .., move |result| {
                    state.store(if result.is_ok() { 3 } else { 4 }, SeqCst);
                });
                return;
            }
            2 => {
                let _ = view.device.poll(wgpu::PollType::Poll);
                if copy.4.load(SeqCst) == 2 {
                    return;
                }
            }
            _ => {}
        }
        if copy.4.load(SeqCst) == 3 {
            let [width, height] = copy.1;
            let size: u32 = if copy.2 == 1 { 8 } else { 4 };
            let mut bytes = Vec::with_capacity((width * height * size) as usize);
            if let Ok(mapped) = copy.0.get_mapped_range(..) {
                for row in mapped.chunks(copy.3 as usize).take(height as usize) {
                    bytes.extend_from_slice(&row[..(width * size) as usize]);
                }
            }
            copy.0.unmap();
            copy.4.store(0, SeqCst);
            ::smartphone::capture::give(copy.1, copy.2, bytes);
        }
        if copy.4.load(SeqCst) == 4 {
            *slot = None;
        }
    }
    let format: u8 = match view.color_format {
        wgpu::TextureFormat::Rgba16Float => 1,
        wgpu::TextureFormat::Rgba8Unorm => 2,
        wgpu::TextureFormat::Rgba8UnormSrgb => 3,
        wgpu::TextureFormat::Bgra8Unorm => 4,
        wgpu::TextureFormat::Bgra8UnormSrgb => 5,
        _ => return,
    };
    let busy = slot
        .as_ref()
        .and_then(|b| b.downcast_ref::<Pending>())
        .is_some_and(|copy| copy.4.load(SeqCst) != 0);
    if busy || !::smartphone::capture::copy_now(view.id) {
        return;
    }
    let [width, height] = view.size;
    let size: u32 = if format == 1 { 8 } else { 4 };
    let row = (width * size).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
        * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let fits = slot
        .as_ref()
        .and_then(|b| b.downcast_ref::<Pending>())
        .is_some_and(|copy| copy.1 == view.size && copy.2 == format);
    if !fits {
        let buffer = view.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smartphone view"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let copy: Pending = (
            buffer,
            view.size,
            format,
            row,
            ::std::sync::Arc::new(::std::sync::atomic::AtomicU8::new(0)),
        );
        *slot = Some(Box::new(copy));
    }
    let Some(copy) = slot.as_mut().and_then(|b| b.downcast_mut::<Pending>()) else {
        return;
    };
    // What the game left out of the view, as it draws it for the screen: the
    // view's own camera is still in the game's buffer.
    type Run = (wgpu::BindGroup, ::core::ops::Range<u32>);
    type Extras = (
        wgpu::TextureFormat,
        wgpu::RenderPipeline,
        wgpu::Buffer,
        wgpu::Buffer,
        Vec<Run>,
    );
    let extras = ::smartphone::capture::take_extras();
    if let Some(extras) = extras.and_then(|b| b.downcast::<Extras>().ok())
        && extras.0 == view.color_format
    {
        let mut pass = view.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("smartphone view extras"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: view.color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: view.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&extras.1);
        pass.set_vertex_buffer(0, extras.2.slice(..));
        pass.set_index_buffer(extras.3.slice(..), wgpu::IndexFormat::Uint32);
        for (texture, quads) in &extras.4 {
            pass.set_bind_group(0, texture, &[]);
            pass.draw_indexed(0..quads.len() as u32 * 6, quads.start as i32 * 4, 0..1);
        }
    }
    view.encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: view.color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &copy.0,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    copy.4.store(1, SeqCst);
}
