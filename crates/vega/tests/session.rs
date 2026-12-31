use std::env;

#[test]
fn a_test_run_inside_a_fleet_session_never_speaks_for_that_session() {
    for name in ["FLEET_EVENT_FILE", "FLEET_SIGNAL_FILE"] {
        assert_eq!(env::var(name).as_deref(), Ok(""), "{name}");
    }
}
