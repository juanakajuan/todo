mod comments;

use std::path::Path;
use std::process::{Command, ExitCode};

use comments::{Lang, comments};

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let comments_ok = check_comments(&root);
    let clippy_ok = clippy(&root);
    if comments_ok && clippy_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn clippy(root: &Path) -> bool {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    Command::new(cargo)
        .current_dir(root)
        .args([
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ])
        .status()
        .is_ok_and(|status| status.success())
}

fn check_comments(root: &Path) -> bool {
    let listed = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", "*.rs", "*.swift", ":!vendor"])
        .output()
        .expect("git ls-files");
    let listed = String::from_utf8(listed.stdout).expect("git prints UTF-8 paths");
    let mut bad = 0;
    for path in listed.split('\0').filter(|p| !p.is_empty()) {
        let Some(lang) = Lang::of(path) else { continue };
        let Ok(src) = std::fs::read_to_string(root.join(path)) else {
            continue;
        };
        for comment in comments(&src, lang).iter().filter(|c| !c.allowed()) {
            bad += 1;
            println!(
                "{path}:{}: {}",
                comment.line,
                comment.text.lines().next().unwrap_or_default()
            );
        }
    }
    if bad > 0 {
        println!(
            "\n{bad} comment(s) with no link. Make the code say it (a name, a type, a test) and delete \
             the comment. Keep one only for a constraint we cannot change, and cite it with an \
             http(s) link. Doc comments (///, //!) are allowed."
        );
    }
    bad == 0
}
