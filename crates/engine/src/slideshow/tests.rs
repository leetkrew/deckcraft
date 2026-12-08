use super::*;
use deckcraft_model::{AnimClass, AnimStart, Animation, Background, ColorRef, Fill, Shape, ShapeId, Slide, SlideId, Xfrm};

fn shape(id: u32, x: f64) -> Shape {
    Shape {
        id: ShapeId(id),
        xfrm: Some(Xfrm::new(x, 64.0, 128.0, 128.0)),
        fill: Some(Fill::solid(ColorRef::rgb(Rgba::rgb(20, 80, 170)))),
        ..Shape::default()
    }
}

fn frame(show: &mut Slideshow) -> Result<Vec<u8>, String> {
    show.frame().map(|image| image.pixels.clone()).ok_or_else(|| "show has no frame".into())
}

fn advance(show: &mut Slideshow, ms: u64) {
    show.advance(Duration::from_millis(ms));
}

#[test]
fn click_build_and_shape_trigger_render_and_pause() -> Result<(), String> {
    let entrance = Animation {
        shape: ShapeId(2),
        class: AnimClass::Entrance,
        effect: "fade".into(),
        start: AnimStart::OnClick,
        duration_ms: 800,
        ..Animation::default()
    };
    let exit = Animation {
        shape: ShapeId(2),
        class: AnimClass::Exit,
        effect: "fadeOut".into(),
        start: AnimStart::OnClick,
        duration_ms: 800,
        trigger: Some(ShapeId(1)),
        ..Animation::default()
    };
    let doc = Arc::new(Presentation {
        slides: vec![Arc::new(Slide { shapes: vec![shape(1, 64.0), shape(2, 256.0)], animations: vec![entrance, exit], ..Slide::default() })],
        ..Presentation::default()
    });
    let mut show = Slideshow::start(doc, FrameSize::new(240, 135)?)?;
    let initial = frame(&mut show)?;
    show.click(ClickTarget::Background)?;
    advance(&mut show, 400);
    let mid = frame(&mut show)?;
    show.pause();
    advance(&mut show, 1000);
    assert!(frame(&mut show)? == mid);
    assert_eq!(show.state()["step"], 0);
    show.resume();
    advance(&mut show, 500);
    let entered = frame(&mut show)?;
    assert!(mid != initial && mid != entered && entered != initial);

    show.click(ClickTarget::Point(100.0, 100.0))?;
    advance(&mut show, 400);
    let exiting = frame(&mut show)?;
    assert!(exiting != entered && exiting != initial);
    advance(&mut show, 500);
    assert!(frame(&mut show)? == initial);
    assert_eq!(show.state()["step"], 1, "shape click consumes no main build or slide");
    Ok(())
}

#[test]
fn navigation_uses_visited_slide_for_forward_and_reverse_transition() -> Result<(), String> {
    let red = Background::Fill { fill: Fill::solid(ColorRef::rgb(Rgba::rgb(180, 0, 0))) };
    let blue = Background::Fill { fill: Fill::solid(ColorRef::rgb(Rgba::rgb(0, 0, 180))) };
    let doc = Arc::new(Presentation {
        slides: vec![
            Arc::new(Slide { id: SlideId(1), background: Some(red), ..Slide::default() }),
            Arc::new(Slide { id: SlideId(2), hidden: true, ..Slide::default() }),
            Arc::new(Slide {
                id: SlideId(3),
                background: Some(blue),
                transition: Some(Transition { kind: "fade".into(), duration_ms: 800, ..Transition::default() }),
                ..Slide::default()
            }),
        ],
        ..Presentation::default()
    });
    let mut show = Slideshow::start(doc, FrameSize::new(96, 54)?)?;
    let first = frame(&mut show)?;
    show.next();
    assert_eq!(show.state()["slide"], 2);
    advance(&mut show, 400);
    let mixed = frame(&mut show)?;
    advance(&mut show, 500);
    let second = frame(&mut show)?;
    assert!(mixed != first && mixed != second && first != second);
    show.previous();
    let reverse_start = frame(&mut show)?;
    assert!(reverse_start == second);
    advance(&mut show, 900);
    assert!(frame(&mut show)? == first);
    Ok(())
}

#[test]
fn static_frame_matches_renderer_and_session_drops_its_document() -> Result<(), String> {
    let doc =
        Arc::new(Presentation { slides: vec![Arc::new(Slide { shapes: vec![shape(1, 64.0)], ..Slide::default() })], ..Presentation::default() });
    let expected = render::render_slide(&doc, 0, &RenderOpts { scale: 0.25, size: Some((240, 135)), ..RenderOpts::default() });
    let doc_ref = Arc::downgrade(&doc);
    let mut show = Slideshow::start(doc, FrameSize::new(240, 135)?)?;
    assert!(frame(&mut show)? == expected.pixels);
    advance(&mut show, 500);
    assert!(frame(&mut show)? == expected.pixels);
    drop(show);
    assert!(doc_ref.upgrade().is_none());
    Ok(())
}

#[test]
fn automatic_build_counts_only_time_after_the_transition() -> Result<(), String> {
    let doc = Arc::new(Presentation {
        slides: vec![Arc::new(Slide {
            shapes: vec![shape(1, 64.0)],
            transition: Some(Transition { kind: "fade".into(), duration_ms: 1000, ..Transition::default() }),
            animations: vec![Animation {
                shape: ShapeId(1),
                class: AnimClass::Entrance,
                effect: "fade".into(),
                start: AnimStart::WithPrevious,
                duration_ms: 500,
                ..Animation::default()
            }],
            ..Slide::default()
        })],
        ..Presentation::default()
    });
    let mut show = Slideshow::start(doc, FrameSize::new(96, 54)?)?;
    advance(&mut show, 800);
    assert_eq!(show.state()["playing"], false);
    advance(&mut show, 300);
    let state = show.state();
    assert!(state["transition"].is_null());
    assert_eq!(state["playing"], true);
    assert_eq!(state["step"], 0);
    advance(&mut show, 500);
    assert_eq!(show.state()["step"], 1);
    Ok(())
}

#[test]
fn whole_slide_fades_match_the_renderer() -> Result<(), String> {
    use deckcraft_anim::{Layer, Source};
    let pattern = |translucent: bool| Image {
        width: 23,
        height: 17,
        pixels: (0..23 * 17_u32)
            .flat_map(|i| {
                let a = if translucent { (i * 37 % 256) as u8 } else { 255 };
                let c = |k: u32| ((i * k % 256) as u8).min(a);
                [c(7), c(13), c(29), a]
            })
            .collect(),
    };
    let old = pattern(false);
    for new in [pattern(false), pattern(true)] {
        for alpha in [0.2, 0.5, 1.0] {
            for layers in [
                vec![Layer::full(Source::Old, 1.0), Layer::full(Source::New, alpha)],
                vec![Layer::full(Source::Old, 1.0 - alpha), Layer::full(Source::Black, alpha), Layer::full(Source::New, alpha)],
                vec![Layer::full(Source::White, 1.0), Layer::full(Source::New, alpha)],
            ] {
                let fast = fade::composite(Some(&old), &new, &layers).ok_or("whole-slide layers take the fade path")?;
                let shared = render::composite_transition(Some(&old), &new, None, &layers);
                assert!(fast.pixels.iter().zip(&shared.pixels).all(|(a, b)| a.abs_diff(*b) <= 1), "alpha {alpha}");
            }
        }
    }
    Ok(())
}
