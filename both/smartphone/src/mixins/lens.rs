fn phone_lens(world: &mut WorldDrawn<'_>) {
    // The pass for one format, its uniform, and the copy of the frame it
    // reads, with their bind group.
    type Pass = (
        wgpu::TextureFormat,
        wgpu::RenderPipeline,
        wgpu::Buffer,
        wgpu::Texture,
        wgpu::BindGroup,
    );
    let usage = world.color.usage();
    if !usage.contains(wgpu::TextureUsages::COPY_SRC)
        || !usage.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
    {
        return;
    }
    // The frame's field of view, from its projection: the length of the
    // matrix's second row is 1 / tan(fov / 2).
    let y = world.view_proj.row(1).truncate().length();
    if !y.is_finite() || y <= 0.0 {
        return;
    }
    let size = world.color.size();
    let Some(uniform) =
        ::smartphone::lens::frame([size.width, size.height], 1.0 / f64::from(y))
    else {
        return;
    };
    let format = world.color.format();
    let device = world.device;
    let mut slot = ::smartphone::lens::gpu();
    let fits = slot
        .as_ref()
        .and_then(|b| b.downcast_ref::<Pass>())
        .is_some_and(|pass| pass.0 == format && pass.3.size() == size);
    if !fits {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("smartphone lens"),
            source: wgpu::ShaderSource::Wgsl(::smartphone::lens::SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("smartphone lens"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smartphone lens"),
            size: uniform.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let copy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("smartphone lens"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = copy.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smartphone lens"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffer.as_entire_binding(),
                },
            ],
        });
        let pass: Pass = (format, pipeline, buffer, copy, group);
        *slot = Some(Box::new(pass));
    }
    let Some(pass) = slot.as_ref().and_then(|b| b.downcast_ref::<Pass>()) else {
        return;
    };
    world.queue.write_buffer(&pass.2, 0, &uniform);
    world.encoder.copy_texture_to_texture(
        world.color.as_image_copy(),
        pass.3.as_image_copy(),
        size,
    );
    let target = world
        .color
        .create_view(&wgpu::TextureViewDescriptor::default());
    {
        let mut draw = world.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("smartphone lens"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        draw.set_pipeline(&pass.1);
        draw.set_bind_group(0, &pass.4, &[]);
        draw.draw(0..3, 0..1);
    }
    ::smartphone::lens::done();
}
