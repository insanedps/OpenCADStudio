//! Repro: LINE's deferred Perpendicular first pick leaves the click point as
//! the base of the dynamic labels and polar tracking.
use super::*;
use crate::snap::SnapType;
use document::{entities::Line, types::Vector3, EntityType};

fn canvas(app: &OpenCADStudio, w: [f64; 3]) -> iced::Point {
    let i = app.active_tab;
    let (vw, vh) = app.tabs[i].scene.selection.borrow().view.vp_size;
    let tile = app.tabs[i].scene.active_model_tile_bounds(vw, vh);
    let b = iced::Rectangle { width: tile.width, height: tile.height, ..Default::default() };
    let s = app.tabs[i].scene.view_state.camera.borrow()
        .project(glam::DVec3::new(w[0], w[1], w[2]), b).unwrap();
    iced::Point::new(s.x + tile.x, s.y + tile.y)
}

fn run(polar: bool) {
    let mut app = OpenCADStudio::new_for_test();
    app.automation_op(r#"{"op":"new"}"#);
    let i = app.active_tab;
    app.tabs[i].scene.selection.borrow_mut().view.vp_size = (1600.0, 800.0);
    {
        let mut host = crate::app::plugin_host::HostSession::new(&mut app, i);
        host.add_entity(EntityType::Line(Line::from_points(
            Vector3::new(0.0, 0.0, 0.0), Vector3::new(0.0, 10.0, 0.0))));
    }
    app.automation_op(r#"{"op":"run","cmd":"ZOOM W -10,-2 10,12"}"#);
    app.snapper.snap_enabled = true;
    app.snapper.enabled = [SnapType::Perpendicular].into_iter().collect();
    app.snapper.grid_snap_on = false;
    app.snapper.otrack_enabled = false;
    app.drafting_settings.ortho_mode = false;
    app.prefs.polar = polar;
    app.prefs.dyn_input = true;
    let _ = app.dispatch_command("LINE");
    let p = canvas(&app, [0.05, 5.0, 0.0]);
    let _ = app.update(Message::Viewport(ViewportMsg::Move(p)));
    println!("hover snap = {:?}", app.snapper.last_snap_world);
    {
        let mut sel = app.tabs[i].scene.selection.borrow_mut();
        sel.input.last_move_pos = Some(p);
        sel.input.left_down = true;
        sel.input.left_press_pos = Some(p);
        sel.input.left_dragging = false;
    }
    let _ = app.on_viewport_left_press();
    let _ = app.update(Message::Viewport(ViewportMsg::LeftRelease));
    println!("after click: entities={} last_point={:?}",
        app.tabs[i].scene.session.document.entity_count(), app.point_input.last_point);
    let q = canvas(&app, [-4.0, 2.0, 0.0]);
    let _ = app.update(Message::Viewport(ViewportMsg::Move(q)));
    let w = app.tabs[i].last_cursor_world;
    let base = app.tabs[i].dyn_anchor.or(app.point_input.last_point).unwrap();
    let d = w - base;
    println!("polar={polar} cursor={w:?} base={base:?} label length={:.3} angle={:.1}",
        d.truncate().length(), d.y.atan2(d.x).to_degrees().rem_euclid(360.0));
    if polar {
        let r = canvas(&app, [-4.0, 1.3, 0.0]);
        let _ = app.update(Message::Viewport(ViewportMsg::Move(r)));
        println!("polar move to (-4,1.3): cursor={:?} polar_guide={:?}", app.tabs[i].last_cursor_world,
            app.tabs[i].scene.previews.preview_wires.iter().map(|w| w.points.clone()).collect::<Vec<_>>());
    }
    for wv in app.tabs[i].scene.previews.preview_wires.iter() {
        println!("preview pts = {:?}", wv.points.iter().take(4).collect::<Vec<_>>());
    }
}

#[test]
fn deferred_perpendicular_line_repro() {
    run(false);
    run(true);
}
