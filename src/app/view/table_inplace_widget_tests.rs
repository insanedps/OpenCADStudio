//! Keyboard capture through the real widget tree and subscriptions, headless.
use super::*;
use iced::futures::{executor::block_on, stream, FutureExt, StreamExt};
use iced_test::core::{renderer::Headless, shell, window};
use iced_test::futures::subscription;
use iced_test::runtime::user_interface::{Cache, UserInterface};

fn focus(
    app: &OpenCADStudio,
    renderer: &mut iced::Renderer,
    cache: &mut Cache,
    task: Task<Message>,
) {
    let mut ui = UserInterface::build(
        app.view_main(),
        iced::Size::new(1600.0, 900.0),
        std::mem::take(cache),
        renderer,
    );
    if let Some(mut actions) = iced_runtime::task::into_stream(task) {
        while let Some(action) = block_on(actions.next()) {
            if let iced_runtime::Action::Widget(mut operation) = action {
                loop {
                    ui.operate(renderer, operation.as_mut());
                    match operation.finish() {
                        iced::advanced::widget::operation::Outcome::Chain(next) => operation = next,
                        _ => break,
                    }
                }
            }
        }
    }
    *cache = ui.into_cache();
}

fn key(
    app: &mut OpenCADStudio,
    renderer: &mut iced::Renderer,
    cache: &mut Cache,
    logical: keyboard::Key,
    code: keyboard::key::Code,
    text: Option<&str>,
    modifiers: keyboard::Modifiers,
) {
    let events = [
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: logical.clone(),
            modified_key: logical,
            physical_key: keyboard::key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: text.map(Into::into),
            repeat: false,
        }),
    ];
    let mut ui = UserInterface::build(
        app.view_main(),
        iced::Size::new(1600.0, 900.0),
        std::mem::take(cache),
        renderer,
    );
    let mut messages = Vec::new();
    let (_, statuses) = ui.update(
        &window::Headless,
        &shell::Waker::noop(),
        &events,
        iced::mouse::Cursor::Unavailable,
        renderer,
        &mut messages,
    );
    *cache = ui.into_cache();
    let window = window::Id::unique();
    for recipe in subscription::into_recipes(app.subscription()) {
        let events: Vec<_> = events
            .iter()
            .zip(&statuses)
            .map(|(event, status)| subscription::Event::Interaction {
                window,
                event: event.clone(),
                status: *status,
            })
            .collect();
        let mut output = recipe.stream(Box::pin(stream::iter(events)));
        while let Some(Some(message)) = output.next().now_or_never() {
            messages.push(message);
        }
    }
    for message in messages {
        let task = app.update(message);
        focus(app, renderer, cache, task);
    }
}

#[test]
fn table_pick_releases_command_input_and_routes_real_keys_into_the_cell() {
    let _guard = crate::headless_ui_lock();
    let (mut app, handle) = crate::app::table_inplace_tests::fixture("abcd");
    let mut renderer = block_on(iced::Renderer::new(
        iced_test::core::renderer::Settings::default(),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let mut cache = Cache::default();
    focus(&app, &mut renderer, &mut cache, app.focus_cmd_input());
    let task = app.dispatch_command("TABLEDIT");
    focus(&app, &mut renderer, &mut cache, task);
    let task = app.feed_command(crate::command::StepInput::Point(glam::DVec3::new(
        10.0, -5.0, 0.0,
    )));
    focus(&app, &mut renderer, &mut cache, task);
    assert_eq!(
        app.table_edit_ui.table_cell_editor.as_ref().map(|c| c.handle),
        Some(handle)
    );
    key(
        &mut app,
        &mut renderer,
        &mut cache,
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft),
        keyboard::key::Code::ArrowLeft,
        None,
        keyboard::Modifiers::empty(),
    );
    key(
        &mut app,
        &mut renderer,
        &mut cache,
        keyboard::Key::Named(keyboard::key::Named::Backspace),
        keyboard::key::Code::Backspace,
        None,
        keyboard::Modifiers::empty(),
    );
    key(
        &mut app,
        &mut renderer,
        &mut cache,
        keyboard::Key::Character("X".into()),
        keyboard::key::Code::KeyX,
        Some("X"),
        keyboard::Modifiers::empty(),
    );
    assert_eq!(app.mtext_editor.as_ref().unwrap().content.text(), "abXd");
    assert!(app.command_line.input.is_empty());
    let accel = if cfg!(target_os = "macos") {
        keyboard::Modifiers::LOGO
    } else {
        keyboard::Modifiers::CTRL
    };
    key(
        &mut app,
        &mut renderer,
        &mut cache,
        keyboard::Key::Character("z".into()),
        keyboard::key::Code::KeyZ,
        None,
        accel,
    );
    assert_eq!(app.mtext_editor.as_ref().unwrap().content.text(), "abd");
    key(
        &mut app,
        &mut renderer,
        &mut cache,
        keyboard::Key::Character("f".into()),
        keyboard::key::Code::KeyF,
        None,
        accel,
    );
    assert!(app.field_dialogs.field_dialog.is_some());
}

/// The window as pixels (RGBA), drawn through the real widget tree.
fn render(app: &OpenCADStudio, renderer: &mut iced::Renderer, size: iced::Size<u32>) -> Vec<u8> {
    use iced_test::core::renderer::Headless as _;
    let mut ui = UserInterface::build(
        app.view_main(),
        iced::Size::new(size.width as f32, size.height as f32),
        Cache::default(),
        renderer,
    );
    let _ = ui.update(
        &window::Headless,
        &shell::Waker::noop(),
        &[],
        iced::mouse::Cursor::Unavailable,
        renderer,
        &mut Vec::new(),
    );
    let theme = app.theme.active_theme.clone();
    ui.draw(
        renderer,
        &theme,
        &iced::advanced::renderer::Style {
            text_color: theme.palette().background.base.text,
        },
        iced::mouse::Cursor::Unavailable,
    );
    renderer.screenshot(size, 1.0, theme.palette().background.base.color)
}

#[test]
fn table_cell_editor_is_drawn_below_the_table_cell_panel() {
    use document::entities::Table;
    use document::types::Vector3;
    use document::EntityType;
    let _guard = crate::headless_ui_lock();
    let mut app = OpenCADStudio::new_for_test();
    app.automation_op(r#"{"op":"new"}"#);
    // A table whose first cell lies under the panel at the drawing's top left.
    let mut table = Table::new(Vector3::new(-41.6, 18.0, 0.0), 3, 4);
    for col in &mut table.columns {
        col.width = 20.0;
    }
    for row in &mut table.rows {
        row.height = 10.0;
    }
    table.cell_mut(0, 0).unwrap().set_text("abcd");
    let i = app.active_tab;
    let handle = app.tabs[i]
        .scene
        .add_entity(EntityType::Table(Box::new(table)));
    app.tabs[i].scene.selection.borrow_mut().view.vp_size = (1600.0, 900.0);
    let mut renderer = block_on(iced::Renderer::new(
        iced_test::core::renderer::Settings::default(),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let _ = app.dispatch_command("TABLEDIT");
    let _ = app.feed_command(crate::command::StepInput::Point(glam::DVec3::new(
        -31.6, 13.0, 0.0,
    )));
    assert_eq!(
        app.table_edit_ui.table_cell_editor.as_ref().map(|c| c.handle),
        Some(handle)
    );
    app.tabs[i]
        .scene
        .select_table_cells(crate::scene::TableCellSelection {
            table: handle,
            anchor: (1, 1),
            end: (2, 2),
        });
    let cell = app.table_cell_canvas().expect("the editor has a cell box");
    let size = iced::Size::new(1600, 900);
    let with_editor = render(&app, &mut renderer, size);
    let editor = app.mtext_editor.take();
    let cell_editor = app.table_edit_ui.table_cell_editor.take();
    let without_editor = render(&app, &mut renderer, size);
    app.mtext_editor = editor;
    app.table_edit_ui.table_cell_editor = cell_editor;
    let changed = with_editor
        .chunks(4)
        .zip(without_editor.chunks(4))
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(n, _)| (n as u32 % size.width, n as u32 / size.width))
        // The UCS icon and the command line's prompt differ too (they hide
        // when the editor is off); keep the box (left of 800 px, above 465)

        .filter(|&(x, y)| y < 465 && x < 800)
        .collect::<Vec<_>>();
    // The viewport's offset in the window, from the box's right edge (its
    // outline is a 2 px stroke centred on it), which lies clear of the panel.
    let x1 = changed.iter().map(|p| p.0).max().expect("the cell box is drawn");
    let ox = x1 as f32 - 1.0 - cell.corners[1].x;
    let box_left = cell.corners[0].x + ox;
    // The panel floats at the drawing's top left, taller than the box and
    // wider than 100 px, so the box's left part is under it: none of the
    // box is drawn there (with the box over the panel, its stroke starts at
    // its left edge).
    let first = changed.iter().map(|p| p.0).min().unwrap() as f32;
    assert!(
        first > box_left + 100.0,
        "the cell editor is drawn over the Table Cell panel: it is drawn from x = {first}, \
         the box starts at x = {box_left}"
    );
}
