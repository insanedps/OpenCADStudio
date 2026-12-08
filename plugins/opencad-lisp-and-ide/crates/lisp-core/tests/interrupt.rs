//! The host's Cancel stops a running evaluation at its next form, once (step D,
//! 2026-12-08). Its own test binary: the interrupt flag is process-wide.

use lisp_core::{clear_interrupt, create_default_env, eval_str, request_interrupt, LispError, FUNCTION_CANCELLED};

#[test]
fn an_interrupt_stops_the_next_form_once() {
    let mut env = create_default_env();
    clear_interrupt();
    assert!(eval_str("(+ 1 2)", &mut env).is_ok());

    request_interrupt();
    match eval_str("(progn (setq a 1) (setq b 2))", &mut env) {
        Err(LispError::Cad(msg)) => assert_eq!(msg, FUNCTION_CANCELLED),
        other => panic!("expected Function cancelled, got {other:?}"),
    }
    // Taken once: an *error* handler or the next command runs normally.
    assert!(eval_str("(+ 1 2)", &mut env).is_ok());

    // A request no evaluation took is forgotten before a new command.
    request_interrupt();
    clear_interrupt();
    assert!(eval_str("(+ 1 2)", &mut env).is_ok());
}
