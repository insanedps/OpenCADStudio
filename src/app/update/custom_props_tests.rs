//! Plugin API `TableOperation::CustomPropertiesSet` (local ELS patch, not upstream).
use crate::app::OpenCADStudio;
use ocs_plugin_api::host::TableOperation;

fn app() -> OpenCADStudio {
    let mut app = OpenCADStudio::new_for_test();
    app.automation_op(r#"{"op":"new"}"#);
    app
}

fn set(app: &mut OpenCADStudio, p: &[(&str, &str)]) -> Result<codec::types::Handle, String> {
    let i = app.active_tab;
    let mut host = crate::app::plugin_host::HostSession::new(app, i);
    host.table_operation(TableOperation::CustomPropertiesSet {
        properties: p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    })
}

fn props(app: &OpenCADStudio) -> Vec<(String, String)> {
    app.tabs[app.active_tab].scene.document.summary_info.custom_properties.clone()
}

#[test]
fn custom_properties_set_replaces_by_name_appends_new_and_undoes_in_one_step() {
    let mut app = app();
    let i = app.active_tab;
    app.tabs[i].scene.document.summary_info.custom_properties = vec![("GPS_Latitudine".into(), "47".into())];
    app.tabs[i].dirty = false;
    set(&mut app, &[("gps_latitudine ", "47.5"), ("PVGIS_Versiune", "6")]).unwrap();
    assert_eq!(
        props(&app),
        vec![("GPS_Latitudine".to_string(), "47.5".to_string()), ("PVGIS_Versiune".to_string(), "6".to_string())]
    );
    assert!(app.tabs[i].dirty);
    let _ = app.update(crate::app::Message::Undo);
    assert_eq!(props(&app), vec![("GPS_Latitudine".to_string(), "47".to_string())]);
}

#[test]
fn custom_properties_set_refuses_empty_or_duplicate_names_and_skips_no_change() {
    let mut app = app();
    assert!(set(&mut app, &[(" ", "x")]).is_err());
    assert!(set(&mut app, &[("A", "1"), ("a", "2")]).is_err());
    assert!(props(&app).is_empty());
    set(&mut app, &[("A", "1")]).unwrap();
    let i = app.active_tab;
    let depth = app.tabs[i].history.undo_stack.len() + usize::from(app.tabs[i].history.pending.is_some());
    set(&mut app, &[("A", "1")]).unwrap();
    let again = app.tabs[i].history.undo_stack.len() + usize::from(app.tabs[i].history.pending.is_some());
    assert_eq!(depth, again, "no change must not add an undo step");
}
