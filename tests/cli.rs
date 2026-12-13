use std::process::Command;
#[test]
fn help_and_version_work_without_a_desktop() {
    for option in ["--help", "--version"] {
        let output = Command::new(env!("CARGO_BIN_EXE_txt"))
            .arg(option)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("txt"));
    }
}
#[test]
fn invalid_arguments_fail_before_starting_the_gui() {
    for args in [
        vec!["--wrap", "0"],
        vec!["--wrap"],
        vec!["--wrap", "241"],
        vec!["--unknown"],
        vec!["one.txt", "two.txt", "--unknown"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_txt"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("txt:"));
    }
}

#[test]
fn multiple_file_arguments_are_accepted_before_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_txt"))
        .args(["one.txt", "two.md", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("[FILE ...]"));
}
