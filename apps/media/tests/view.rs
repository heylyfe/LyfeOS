use media::{ImageView, MAX_ZOOM, MIN_ZOOM};

#[test]
fn fit_centers_without_upscaling_and_tracks_viewport() {
    let mut view = ImageView::default();
    view.reset(100, 50, 500.0, 500.0);
    let layout = view.layout();
    assert_eq!(layout.scale, 1.0);
    assert_eq!((layout.x, layout.y), (200.0, 225.0));
    view.set_viewport(40.0, 40.0);
    assert_eq!(view.layout().scale, 0.4);
    assert_eq!((view.layout().width, view.layout().height), (40.0, 20.0));
}

#[test]
fn zoom_pan_and_actual_size_are_deterministic() {
    let mut view = ImageView::default();
    view.reset(100, 100, 200.0, 200.0);
    view.zoom_by(2.0);
    assert_eq!(view.scale(), 2.0);
    view.pan_by(15.0, -10.0);
    assert_eq!((view.layout().x, view.layout().y), (15.0, -10.0));
    view.actual_size();
    assert_eq!(view.scale(), 1.0);
    assert_eq!((view.layout().x, view.layout().y), (50.0, 50.0));
    view.zoom_by(1000.0);
    assert_eq!(view.scale(), MAX_ZOOM);
    view.zoom_by(0.000_001);
    assert_eq!(view.scale(), MIN_ZOOM);
}

#[test]
fn rotation_swaps_dimensions_and_fit_recalculates() {
    let mut view = ImageView::default();
    view.reset(100, 50, 40.0, 40.0);
    assert_eq!(view.scale(), 0.4);
    view.rotate_clockwise();
    assert_eq!(view.rotation(), 1);
    assert_eq!((view.layout().width, view.layout().height), (20.0, 40.0));
    view.rotate_counterclockwise();
    assert_eq!(view.rotation(), 0);
    view.rotate_counterclockwise();
    assert_eq!(view.rotation(), 3);
}

#[test]
fn invalid_viewport_and_zoom_values_are_safe() {
    let mut view = ImageView::default();
    view.reset(0, 0, f64::NAN, f64::INFINITY);
    assert!(view.layout().width.is_finite());
    let scale = view.scale();
    view.zoom_by(f64::NAN);
    view.zoom_by(-2.0);
    assert_eq!(view.scale(), scale);
    view.pan_by(f64::NAN, 4.0);
    assert!(view.layout().x.is_finite());
}
