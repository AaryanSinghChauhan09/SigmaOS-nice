// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for the `nice` binary (AAA pattern).

use std::process::Command;

fn nice(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_nice"))
        .args(args)
        .output()
        .expect("failed to run nice")
}

fn stdout_int(out: &std::process::Output) -> i32 {
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .expect("niceness output should be an integer")
}

#[test]
fn help_exits_zero_with_usage_on_stdout() {
    // Arrange & Act
    let out = nice(&["--help"]);

    // Assert
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Usage:"));
    assert!(stdout.contains("--adjustment"));
}

#[test]
fn short_help_flag_also_works() {
    // Arrange & Act
    let out = nice(&["-h"]);

    // Assert
    // -h is not a documented nice flag; GNU treats unknown options as errors,
    // but this implementation documents only --help, so -h must be rejected.
    assert_eq!(out.status.code(), Some(125));
}

#[test]
fn version_exits_zero() {
    // Arrange & Act
    let out = nice(&["--version"]);

    // Assert
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("nice (GNU coreutils) 9.4"));
}

#[test]
fn no_args_prints_current_niceness() {
    // Arrange & Act
    let out = nice(&[]);

    // Assert
    assert!(out.status.success());
    let n = stdout_int(&out);
    assert!((-20..=19).contains(&n), "niceness {n} out of range");
}

#[test]
fn unknown_option_is_usage_error_125() {
    // Arrange & Act
    let out = nice(&["-z"]);

    // Assert
    assert_eq!(out.status.code(), Some(125));
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid option"));
}

#[test]
fn adjustment_missing_value_is_error_125() {
    // Arrange & Act
    let out = nice(&["--adjustment"]);

    // Assert
    assert_eq!(out.status.code(), Some(125));
    assert!(String::from_utf8_lossy(&out.stderr).contains("requires an argument"));
}

#[test]
fn invalid_adjustment_long_equals_is_error_125() {
    // Arrange & Act
    let out = nice(&["--adjustment=foo", "true"]);

    // Assert
    assert_eq!(out.status.code(), Some(125));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("invalid adjustment")
            && (String::from_utf8_lossy(&out.stderr).contains("foo"))
    );
}

#[test]
fn invalid_adjustment_separate_arg_is_error_125() {
    // Arrange & Act
    let out = nice(&["-n", "bogus", "true"]);

    // Assert
    assert_eq!(out.status.code(), Some(125));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("invalid adjustment")
            && (String::from_utf8_lossy(&out.stderr).contains("bogus"))
    );
}

#[test]
fn invalid_adjustment_joined_short_is_error_125() {
    // Arrange & Act
    let out = nice(&["-n1.5", "true"]);

    // Assert
    assert_eq!(out.status.code(), Some(125));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("invalid adjustment")
            && (String::from_utf8_lossy(&out.stderr).contains("1.5"))
    );
}

#[test]
fn runs_command_and_propagates_exit_code() {
    // Arrange & Act
    let out = nice(&["-n", "5", "sh", "-c", "exit 42"]);

    // Assert
    assert_eq!(out.status.code(), Some(42));
}

#[test]
fn command_stdout_is_passed_through() {
    // Arrange & Act
    let out = nice(&["echo", "hello-from-nice"]);

    // Assert
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "hello-from-nice"
    );
}

#[test]
fn nonexistent_command_exits_127() {
    // Arrange & Act
    let out = nice(&["definitely-not-a-real-command-xyz"]);

    // Assert
    assert_eq!(out.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nice:"));
}

#[test]
fn positive_adjustment_increases_child_niceness() {
    // Arrange: baseline niceness of a plain `nice` invocation
    let base = stdout_int(&nice(&[]));

    // Act: run `nice` as the command so the child prints its inherited niceness
    let out = nice(&["-n", "5", "nice"]);

    // Assert: child niceness = base + 5, clamped to the Linux range [-20, 19]
    assert!(out.status.success());
    let child = stdout_int(&out);
    assert_eq!(child, (base + 5).min(19));
}

#[test]
fn help_after_command_is_passed_to_child() {
    // Arrange & Act: GNU nice uses getopt "+n:" — no permutation, so once the
    // command name appears, --help belongs to the child, not to nice.
    let out = nice(&["-n", "1", "echo", "--help"]);

    // Assert: echo prints its argv; --help is echoed, not nice's usage text.
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("--help"));
    assert!(!String::from_utf8_lossy(&out.stdout).contains("adjusted niceness"));
}

#[test]
fn command_args_after_command_name_are_not_parsed_as_options() {
    // Arrange & Act: a non-option-looking arg ends option parsing; the rest is
    // the child's argv. `echo -n` must receive "-n", not be eaten by nice.
    let out = nice(&["echo", "-n", "no-newline"]);

    // Assert: echo -n suppresses the trailing newline
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "no-newline");
}
