fn phone_render_frame(game: &mut Game<'_>) -> Result<bool> {
    use horizon_client::gfx;
    let gather = |renderer: &Renderer, frame: &Frame<'_>| {
        // What the game leaves out of a world view: the quads drawn with the
        // mods' own textures. Each run of them, with its texture.
        type Run = (wgpu::BindGroup, ::core::ops::Range<u32>);
        // The view's format, the pipeline, the quads' corners, the game's
        // quad indices.
        type Extras = (
            wgpu::TextureFormat,
            wgpu::RenderPipeline,
            wgpu::Buffer,
            wgpu::Buffer,
            Vec<Run>,
        );
        if !::smartphone::capture::wanted() {
            return;
        }
        let mut corners = Vec::new();
        let mut runs: Vec<Run> = Vec::new();
        let mut last = None;
        for quad in frame.entities.as_chunks::<4>().0 {
            if !gfx::is_dynamic_overlay(quad[0].layer & 0xffff) {
                continue;
            }
            let handle = gfx::dynamic_texture_handle(&quad[0]);
            // Made when the last frame drew the texture: one it didn't draw
            // yet waits for the next picture.
            let Some((_, texture)) = renderer.entity_dynamic.groups.get(&handle) else {
                continue;
            };
            let at = (corners.len() / 4) as u32;
            if at >= renderer.index_quads {
                break;
            }
            corners.extend_from_slice(quad);
            match runs.last_mut() {
                Some(run) if last == Some(handle) => run.1.end = at + 1,
                _ => runs.push((texture.clone(), at..at + 1)),
            }
            last = Some(handle);
        }
        let mut extras: Option<Extras> = None;
        if !runs.is_empty() {
            let bytes: &[u8] = bytemuck::cast_slice(&corners);
            let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("smartphone view extras"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            renderer.queue.write_buffer(&buffer, 0, bytes);
            extras = Some((
                renderer.output.frame.format,
                renderer.entity_pipeline.clone(),
                buffer,
                renderer.indices.clone(),
                runs,
            ));
        }
        ::smartphone::capture::set_extras(extras.map(|e| Box::new(e) as _));
    };
    // As the game does it, what the phone's camera needs first.
    game.render_with(|renderer, frame| {
        gather(renderer, frame);
        horizon_client::spans::time("renderer", || renderer.render(frame))
    })
}
