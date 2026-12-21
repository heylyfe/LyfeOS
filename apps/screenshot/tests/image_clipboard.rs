use screenshot::{
    build_dib, decode_dib, ClipboardPayload, Frame, ImageError, Rect, MAX_FRAME_BYTES,
};
use std::io::Cursor;

fn padded_frame() -> Frame {
    let pixels = vec![
        1, 2, 3, 4, 5, 6, 7, 8, 90, 91, 92, 93, 9, 10, 11, 12, 13, 14, 15, 16, 94, 95, 96, 97,
    ];
    Frame::new(2, 2, 12, pixels).unwrap()
}

#[test]
fn padded_stride_crop_and_rgba_conversion_preserve_alpha_and_ignore_padding() {
    let frame = padded_frame();
    assert_eq!(frame.pixel(0, 0), Some([1, 2, 3, 4]));
    assert_eq!(frame.pixel(1, 0), Some([5, 6, 7, 8]));
    assert_eq!(frame.pixel(0, 1), Some([9, 10, 11, 12]));
    assert_eq!(
        frame.to_rgba(),
        vec![3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13, 16]
    );

    let crop = frame.crop(Rect::new(1, 0, 2, 2)).unwrap();
    assert_eq!(crop.stride(), 4);
    assert_eq!(crop.pixels(), vec![5, 6, 7, 8, 13, 14, 15, 16]);
    assert_eq!(crop.pixel(0, 1), Some([13, 14, 15, 16]));
    assert!(frame.crop(Rect::new(0, 0, 0, 2)).is_err());
    assert!(frame.crop(Rect::new(-1, 0, 1, 1)).is_err());
}

#[test]
fn opaque_capture_sets_only_pixel_alpha() {
    let frame = Frame::opaque_bgra(1, 1, 8, vec![1, 2, 3, 0, 99, 98, 97, 96]).unwrap();
    assert_eq!(frame.pixels(), vec![1, 2, 3, 255, 99, 98, 97, 96]);
}

#[test]
fn dib_is_bottom_up_packed_and_dibv5_has_alpha_masks() {
    let frame = padded_frame();
    let dib = build_dib(&frame, false).unwrap();
    assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
    assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
    assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
    assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);
    assert_eq!(
        &dib[40..],
        &[9, 10, 11, 12, 13, 14, 15, 16, 1, 2, 3, 4, 5, 6, 7, 8]
    );

    let dibv5 = build_dib(&frame, true).unwrap();
    assert_eq!(u32::from_le_bytes(dibv5[0..4].try_into().unwrap()), 124);
    assert_eq!(
        u32::from_le_bytes(dibv5[40..44].try_into().unwrap()),
        0x00ff_0000
    );
    assert_eq!(
        u32::from_le_bytes(dibv5[52..56].try_into().unwrap()),
        0xff00_0000
    );
    assert_eq!(
        u32::from_le_bytes(dibv5[56..60].try_into().unwrap()),
        0x7352_4742
    );
    assert_eq!(&dibv5[96..108], &[0; 12]);
    assert_eq!(u32::from_le_bytes(dibv5[108..112].try_into().unwrap()), 4);
    assert_eq!(&dibv5[124..], &dib[40..]);
}

#[test]
fn dib_decoder_round_trips_both_header_versions_and_rejects_truncation() {
    let frame = padded_frame();
    for version5 in [false, true] {
        let dib = build_dib(&frame, version5).unwrap();
        let decoded = decode_dib(&dib).unwrap();
        assert_eq!(decoded.to_rgba(), frame.to_rgba());
        assert!(decode_dib(&dib[..dib.len() - 1]).is_err());
    }
    let mut top_down = build_dib(&frame, false).unwrap();
    top_down[8..12].copy_from_slice(&(-2_i32).to_le_bytes());
    let rows = top_down[40..].to_vec();
    top_down[40..48].copy_from_slice(&rows[8..16]);
    top_down[48..56].copy_from_slice(&rows[..8]);
    assert_eq!(decode_dib(&top_down).unwrap().to_rgba(), frame.to_rgba());
}

#[test]
fn png_round_trip_preserves_rgba() {
    let frame = padded_frame();
    let encoded = frame.encode_png().unwrap();
    assert_eq!(&encoded[..8], b"\x89PNG\r\n\x1a\n");
    let decoder = png::Decoder::new(Cursor::new(encoded));
    let mut reader = decoder.read_info().unwrap();
    let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buffer).unwrap();
    assert_eq!(info.width, 2);
    assert_eq!(info.height, 2);
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(&buffer[..info.buffer_size()], frame.to_rgba());
}

#[test]
fn clipboard_payload_defers_png_and_builds_bounded_thumbnails() {
    let payload = ClipboardPayload::new(padded_frame()).unwrap();
    assert_eq!(payload.dib().len(), 40 + 16);
    assert_eq!(payload.dibv5().len(), 124 + 16);
    let thumbnail = payload.frame().thumbnail(1).unwrap();
    assert_eq!((thumbnail.width(), thumbnail.height()), (1, 1));
    assert_eq!(
        &payload.render_thumbnail_png(1).unwrap()[..8],
        b"\x89PNG\r\n\x1a\n"
    );
    assert!(payload.byte_len() <= screenshot::MAX_PAYLOAD_BYTES);
}

#[test]
fn invalid_dimensions_strides_and_large_frames_are_rejected() {
    assert_eq!(
        Frame::packed_bgra(0, 1, vec![]),
        Err(ImageError::InvalidDimensions)
    );
    assert_eq!(
        Frame::new(2, 2, 4, vec![0; 16]),
        Err(ImageError::InvalidStride)
    );
    assert_eq!(
        Frame::new(1, 1, 4, vec![0; 5]),
        Err(ImageError::InvalidBuffer)
    );
    let width = (MAX_FRAME_BYTES / 4 + 1) as u32;
    assert!(Frame::packed_bgra(width, 1, vec![0; MAX_FRAME_BYTES + 4]).is_err());
}

#[test]
fn rgba_and_bgra_round_trip() {
    let frame = padded_frame();
    let rgba = frame.to_rgba();
    let converted = Frame::from_rgba(2, 2, &rgba).unwrap();
    assert_eq!(converted.to_rgba(), rgba);
    assert_eq!(
        converted.pixels(),
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    );
}
