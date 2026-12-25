use crate::api::application_startup::*;
use ::application::AppContext;

fn startup() -> StartupState {
    StartupState::new(StartupSnapshot {
        is_debug_build: true,
        backdrop: BackdropKind::Opaque,
        chrome: WindowChromeMetrics {
            #[cfg(target_os = "linux")]
            mode: WindowChromeMode::ClientDrawn,
            #[cfg(not(target_os = "linux"))]
            mode: WindowChromeMode::NativeStandard,
            controls: vec![],
            #[cfg(target_os = "macos")]
            controls_side: WindowControlsSide::Left,
            #[cfg(not(target_os = "macos"))]
            controls_side: WindowControlsSide::Right,
            left_control_count: 0,
            title_bar_height: 0.0,
            controls_inset_start: 0.0,
            controls_inset_end: 0.0,
            scale_factor: 1.0,
        },
    })
}

#[tokio::test]
async fn readiness_before_and_after_initialization() {
    let directory = tempfile::tempdir().unwrap();
    let state = startup();
    let first = state.resources();
    let second = state.resources();
    tokio::pin!(first, second);
    tokio::select! {
        biased;
        _ = &mut first => panic!("first request returned before initialization"),
        _ = &mut second => panic!("second request returned before initialization"),
        () = std::future::ready(()) => {}
    }
    let context = AppContext::initialize(directory.path(), &directory.path().join("data"))
        .await
        .unwrap();
    state.complete_resources(Ok(context));
    let ready = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let context = first.await.unwrap();
        assert!(std::sync::Arc::ptr_eq(&context, &second.await.unwrap()));
        assert!(std::sync::Arc::ptr_eq(&context, &state.resources().await.unwrap()));
        context
    })
    .await
    .unwrap();
    assert_eq!(
        ready.infrastructure.database_file_path(),
        directory
            .path()
            .join("data")
            .join(::application::APPLICATION_DATABASE_FILE_NAME)
    );
    ready
        .configuration
        .set("app.theme".to_owned(), "black".into())
        .await
        .unwrap();
    assert_eq!(
        state
            .resources()
            .await
            .unwrap()
            .configuration
            .get("app.theme")
            .await
            .unwrap(),
        "black"
    );
    assert_eq!(ready.infrastructure.schema_version().await.unwrap().0, 1);
    ready.infrastructure.close().await;
}

#[tokio::test]
async fn initialization_error_is_retained_without_subscribers() {
    let state = startup();
    state.complete_resources(Err("failed".into()));
    state.complete_resources(Err("duplicate".into()));
    assert_eq!(state.resources().await.err().as_deref(), Some("failed"));
}

#[test]
fn interactive_regions_require_finite_coordinates_and_nonnegative_dimensions() {
    let rect = LogicalRect {
        x: -1.0,
        y: 2.0,
        width: 0.0,
        height: 3.0,
    };
    assert!(is_valid_interactive_region(&rect));
    assert!(!is_valid_interactive_region(&LogicalRect { x: f64::NAN, ..rect }));
    assert!(!is_valid_interactive_region(&LogicalRect {
        height: f64::INFINITY,
        ..rect
    }));
    assert!(!is_valid_interactive_region(&LogicalRect { width: -0.1, ..rect }));
}
