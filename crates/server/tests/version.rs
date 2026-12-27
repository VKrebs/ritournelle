use std::process::Command;

#[test]
fn program_tells_the_version_of_the_shared_rules() {
    let output = Command::new(env!("CARGO_BIN_EXE_ritournelle"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    let expected = format!("ritournelle {}\n", ritournelle_core::version());
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn program_without_arguments_prints_help_and_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_ritournelle"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let help = String::from_utf8(output.stderr).unwrap();
    assert!(help.contains("Usage: ritournelle"), "{help}");
}
