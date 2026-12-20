use preview::{preview_bytes, ImageFormat, Preview, PreviewError, PreviewKind, PreviewOptions};

#[test]
fn svg_is_rasterized_to_bounded_straight_alpha_rgba() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="#1845F5"/></svg>"##;
    let options = PreviewOptions {
        max_thumbnail_dimension: 64,
        ..PreviewOptions::default()
    };
    let preview = preview_bytes(PreviewKind::Svg, svg, &options).unwrap();
    let Preview::Image(image) = preview else {
        panic!("wrong preview kind");
    };
    assert_eq!(image.format, ImageFormat::Svg);
    assert_eq!((image.width, image.height), (120, 60));
    assert_eq!((image.thumbnail.width, image.thumbnail.height), (64, 32));
    assert_eq!(image.thumbnail.rgba.len(), 64 * 32 * 4);
    assert!(image
        .thumbnail
        .rgba
        .chunks_exact(4)
        .any(|pixel| pixel[3] != 0));
}

#[test]
fn svg_dtd_and_excess_nodes_are_rejected() {
    let dtd = br#"<!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">&xxe;</svg>"#;
    assert!(matches!(
        preview_bytes(PreviewKind::Svg, dtd, &PreviewOptions::default()),
        Err(PreviewError::InvalidData(_))
    ));

    let options = PreviewOptions {
        max_svg_nodes: 1,
        ..PreviewOptions::default()
    };
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#;
    assert!(preview_bytes(PreviewKind::Svg, svg, &options).is_err());
}

#[test]
fn huge_svg_dimensions_are_rejected_before_allocation() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="1000000" height="1000000"><rect width="1000000" height="1000000"/></svg>"#;
    assert!(matches!(
        preview_bytes(PreviewKind::Svg, svg, &PreviewOptions::default()),
        Err(PreviewError::LimitExceeded("image dimension cap"))
    ));
}

#[test]
fn svg_scripts_and_all_image_references_are_ignored() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="20"><script>alert(1)</script><image href="file:///etc/passwd" width="20" height="20"/><image xlink:href="data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=" width="20" height="20"/><rect width="20" height="20" fill="red"/></svg>"#;
    let preview = preview_bytes(PreviewKind::Svg, svg, &PreviewOptions::default()).unwrap();
    let Preview::Image(image) = preview else {
        panic!("wrong preview kind");
    };
    assert!(image
        .thumbnail
        .rgba
        .chunks_exact(4)
        .any(|pixel| pixel[3] != 0));
}
