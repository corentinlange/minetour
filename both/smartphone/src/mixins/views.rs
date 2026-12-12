fn phone_view(views: &mut WorldViews<'_>) {
    if let Some(aim) = ::smartphone::capture::view() {
        let [x, y, z] = aim.camera;
        let view = WorldView::new(
            ::smartphone::capture::VIEW_ID,
            DVec3::new(x, y, z),
            aim.yaw,
            aim.pitch,
            aim.fov,
            aim.size,
        );
        let _ = views.push(view);
    }
}
