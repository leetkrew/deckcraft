//! Playback pieces the windowed show keeps in `deckcraft-ui-egui`, which the engine cannot depend
//! on: animated shape state, pointer hit testing through an animation, Morph frames between visited
//! slides and transition layers when the show goes backwards. Built on public renderer and
//! animation APIs only.

use deckcraft_anim::{AnimState, Layer, Source, StepStamp, Timeline, TriggerPlay};
use deckcraft_model::{Presentation, ShapeId};
use deckcraft_render::{self as render, Image, ParaState, PathMorph, RenderOpts, ShapeState, TextMorph};

/// A shape and its paragraph builds at the slideshow's ordered playheads.
pub(super) fn shape_state(timeline: &Timeline, id: ShapeId, step: usize, elapsed: f64, plays: &[TriggerPlay], stamps: &[StepStamp]) -> ShapeState {
    let state = |paragraph| timeline.state_ordered(id, paragraph, step, elapsed, plays, stamps);
    ShapeState {
        paras: timeline.paragraph_targets(id).into_iter().map(|p| (p, ParaState::from(state(Some(p))))).collect(),
        ..ShapeState::from(state(None))
    }
}

/// Undo a shape animation relative to its slide-space center for pointer hit testing.
pub(super) fn inverse_animation_point(p: (f64, f64), center: (f64, f64), state: AnimState) -> Option<(f64, f64)> {
    if state.scale_x.abs() <= f64::EPSILON || state.scale_y.abs() <= f64::EPSILON {
        return None;
    }
    let (x, y) = (p.0 - center.0 - state.offset_x, p.1 - center.1 - state.offset_y);
    let angle = -state.rotate.to_radians();
    let (x, y) = (x * angle.cos() - y * angle.sin(), x * angle.sin() + y * angle.cos());
    Some((center.0 + x / state.scale_x, center.1 + y / state.scale_y))
}

/// Draw a Morph between the two visited slide indices, including non-adjacent slides. `None` once
/// the Morph has finished (`t` at 1), when the new slide is drawn as it is.
pub(super) fn render_morph(
    pres: &Presentation,
    (from, to): (usize, usize),
    t: f64,
    opts: RenderOpts,
    hidden: &dyn Fn(ShapeId) -> bool,
) -> Option<Image> {
    let old = pres.slides.get(from)?;
    let new = pres.slides.get(to)?;
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    if t >= 1.0 {
        return None;
    }
    let m = deckcraft_anim::morph_frame(pres, old, new, t, hidden);
    let state = |id: ShapeId| ShapeState { opacity: m.opacity_of(id), ..Default::default() };
    let opts = RenderOpts { state: Some(&state), ..opts };
    let text: Vec<TextMorph> =
        m.text.iter().map(|x| TextMorph { old: x.old, new: x.new, from: x.from, to: x.to, chars: x.chars, t: m.mix }).collect();
    let paths: Vec<PathMorph> =
        m.paths.iter().map(|x| PathMorph { id: x.id, from: x.from.clone(), from_box: x.from_box, to_box: x.to_box, t: m.mix }).collect();
    Some(render::render_blend(pres, (from, to), m.mix, &m.shapes, &text, &paths, &opts))
}

/// Transition layers at `p`; going back exchanges sources while running the departed slide's transition backwards.
pub(super) fn transition_layers(kind: &str, option: &str, reverse: bool, p: f64, aspect: f64) -> Vec<Layer> {
    if !reverse {
        return deckcraft_anim::transition_frame(kind, option, p, aspect);
    }
    let mut layers = deckcraft_anim::transition_frame(kind, option, 1.0 - p, aspect);
    for layer in &mut layers {
        layer.source = swap_old_new(layer.source);
    }
    layers
}

fn swap_old_new(source: Source) -> Source {
    match source {
        Source::Old => Source::New,
        Source::New => Source::Old,
        Source::OldBack => Source::NewBack,
        Source::NewBack => Source::OldBack,
        Source::OldContent => Source::NewContent,
        Source::NewContent => Source::OldContent,
        Source::Black | Source::White => source,
    }
}
