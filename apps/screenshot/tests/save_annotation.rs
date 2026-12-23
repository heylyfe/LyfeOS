mod common;

use screenshot::theme::ScreenshotColors;
use screenshot::{
    file_name_at, save_bytes, Annotation, AnnotationDocument, AnnotationError, Frame, Point, Rect,
    MAX_ANNOTATIONS, MAX_PEN_POINTS,
};

#[test]
fn file_names_are_utc_and_cover_epoch_leap_day_and_pre_epoch() {
    assert_eq!(
        file_name_at(0).unwrap(),
        "screenshot-19700101-000000-000Z.png"
    );
    assert_eq!(
        file_name_at(951_782_400_000).unwrap(),
        "screenshot-20000229-000000-000Z.png"
    );
    assert_eq!(
        file_name_at(-1).unwrap(),
        "screenshot-19691231-235959-999Z.png"
    );
}

#[test]
fn safe_save_never_overwrites_and_allocates_suffixes() {
    let directory = common::TempDir::new();
    let first = save_bytes(b"first", &directory.string(), 0).unwrap();
    let second = save_bytes(b"second", &directory.string(), 0).unwrap();
    assert_ne!(first, second);
    assert_eq!(std::fs::read(first).unwrap(), b"first");
    assert_eq!(std::fs::read(&second).unwrap(), b"second");
    assert!(second
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("-1.png"));
}

#[test]
fn save_rejects_traversal_and_symlink_folders() {
    let directory = common::TempDir::new();
    assert!(save_bytes(b"x", "relative/path", 0).is_err());
    assert!(save_bytes(b"x", &format!("{}/../escape", directory.string()), 0).is_err());

    #[cfg(unix)]
    {
        let target = directory.path().join("target");
        let link = directory.path().join("link");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let nested = link.join("new").join("screenshots");
        assert!(save_bytes(b"x", &nested.to_string_lossy(), 0).is_err());
        assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
    }
}

#[test]
fn annotation_tools_render_and_redaction_uses_tokens() {
    let frame = Frame::packed_bgra(40, 40, vec![255; 40 * 40 * 4]).unwrap();
    let mut document = AnnotationDocument::new(frame);
    document
        .add(Annotation::Outline(Rect::new(1, 1, 20, 20)))
        .unwrap();
    document
        .add(Annotation::Arrow {
            start: Point::new(2, 30),
            end: Point::new(30, 10),
        })
        .unwrap();
    document
        .add(Annotation::Text {
            at: Point::new(2, 2),
            text: "A".to_owned(),
        })
        .unwrap();
    document
        .add(Annotation::Blur(Rect::new(20, 20, 30, 30)))
        .unwrap();
    document
        .add(Annotation::Redact(Rect::new(30, 30, 40, 40)))
        .unwrap();
    let rendered = document.render().unwrap();
    assert_ne!(rendered.pixels(), vec![255; 40 * 40 * 4]);
    let colors = ScreenshotColors::default();
    assert_eq!(rendered.pixel(35, 35), Some(colors.ink.channels()));
    assert_eq!(
        colors.cobalt.channels(),
        screenshot::theme::Bgra::from_rgb(design_tokens::ui::UiTheme::dark().accent_fill)
            .channels()
    );
    assert!(document.undo());
    assert_eq!(document.operations().len(), 4);
}

#[test]
fn pen_renders_freehand_segments_and_validates_bounds() {
    let frame = Frame::packed_bgra(20, 20, vec![255; 20 * 20 * 4]).unwrap();
    let mut document = AnnotationDocument::new(frame);
    document
        .add(Annotation::Pen(vec![
            Point::new(1, 1),
            Point::new(5, 5),
            Point::new(10, 2),
        ]))
        .unwrap();
    let rendered = document.render().unwrap();
    assert_ne!(rendered.pixel(3, 3), Some([255, 255, 255, 255]));
    assert_eq!(
        document.add(Annotation::Pen(vec![Point::new(1, 1)])),
        Err(AnnotationError::InvalidPen)
    );
    assert_eq!(
        document.add(Annotation::Pen(vec![Point::new(1, 1), Point::new(20, 20),])),
        Err(AnnotationError::InvalidPen)
    );
    assert_eq!(
        document.add(Annotation::Pen(vec![Point::new(0, 0); MAX_PEN_POINTS + 1])),
        Err(AnnotationError::InvalidPen)
    );
}

#[test]
fn blurred_letters_cannot_be_read() {
    // Black strokes two pixels wide on white, like text.
    let pixels = (0..32 * 32)
        .flat_map(|index| {
            if index % 32 / 2 % 2 == 0 {
                [0, 0, 0, 255]
            } else {
                [255; 4]
            }
        })
        .collect();
    let mut document = AnnotationDocument::new(Frame::packed_bgra(32, 32, pixels).unwrap());
    document
        .add(Annotation::Blur(Rect::new(0, 0, 32, 16)))
        .unwrap();
    let rendered = document.render().unwrap();
    for x in 0..32 {
        assert_eq!(rendered.pixel(x, 8), Some([127, 127, 127, 255]));
    }
    assert_eq!(rendered.pixel(0, 16), Some([0, 0, 0, 255]));
}

#[test]
fn french_text_is_drawn() {
    let render = |text: &str| {
        let frame = Frame::packed_bgra(200, 40, vec![255; 200 * 40 * 4]).unwrap();
        let mut document = AnnotationDocument::new(frame);
        document
            .add(Annotation::Text {
                at: Point::new(4, 4),
                text: text.to_owned(),
            })
            .unwrap();
        document.render().unwrap().pixels().to_vec()
    };
    assert_ne!(render("été"), render("ete"));
    assert_eq!(render("l’œuf"), render("l'oeuf"));
}

#[test]
fn step_markers_render_sequence_numbers_and_follow_undo() {
    let frame = Frame::packed_bgra(100, 80, vec![255; 100 * 80 * 4]).unwrap();
    let at = Point::new(20, 20);
    let mut first = AnnotationDocument::new(frame.clone());
    first.add(Annotation::Step(at)).unwrap();
    let first_render = first.render().unwrap();

    let mut second = AnnotationDocument::new(frame.clone());
    second.add(Annotation::Step(Point::new(70, 60))).unwrap();
    second.add(Annotation::Step(at)).unwrap();
    assert_eq!(second.step_count(), 2);
    let second_render = second.render().unwrap();
    let crop = |frame: &Frame| {
        (0..40)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .map(|(x, y)| frame.pixel(x, y).unwrap())
            .collect::<Vec<_>>()
    };
    assert_ne!(crop(&first_render), crop(&second_render));

    second.undo();
    assert_eq!(second.step_count(), 1);
    second.add(Annotation::Step(at)).unwrap();
    assert_eq!(second.render().unwrap().pixels(), second_render.pixels());
    assert_eq!(
        second.add(Annotation::Step(Point::new(-1, 0))),
        Err(AnnotationError::OutsideImage)
    );
}

#[test]
fn annotation_validation_is_bounded() {
    let frame = Frame::packed_bgra(10, 10, vec![255; 10 * 10 * 4]).unwrap();
    let mut document = AnnotationDocument::new(frame);
    assert_eq!(
        document.add(Annotation::Redact(Rect::new(-1, 0, 5, 5))),
        Err(AnnotationError::OutsideImage)
    );
    assert_eq!(
        document.add(Annotation::Text {
            at: Point::new(0, 0),
            text: String::new(),
        }),
        Err(AnnotationError::InvalidText)
    );
    assert_eq!(
        document.add(Annotation::Text {
            at: Point::new(0, 0),
            text: "屏幕".to_owned(),
        }),
        Err(AnnotationError::UnsupportedText)
    );
    for _ in 0..MAX_ANNOTATIONS {
        document
            .add(Annotation::Redact(Rect::new(0, 0, 1, 1)))
            .unwrap();
    }
    assert_eq!(
        document.add(Annotation::Redact(Rect::new(0, 0, 1, 1))),
        Err(AnnotationError::TooManyOperations)
    );
}
