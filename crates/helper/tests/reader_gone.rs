use std::{io, process::Command};

/// `| head -1`, or a pane closed in the middle of a call.
#[test]
fn a_reader_that_left_is_no_crash() {
    let segfight = |words: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_segfight"));
        command
            .args(["--home", env!("CARGO_TARGET_TMPDIR")])
            .args(words);
        command
    };
    let gone = || io::pipe().unwrap().1;

    let told = segfight(&["opponents"]).stdout(gone()).status().unwrap();
    assert_eq!(told.code(), Some(0));
    let refused = segfight(&["no-such-command"])
        .stderr(gone())
        .status()
        .unwrap();
    assert_eq!(refused.code(), Some(1));
}
