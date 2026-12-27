use super::compile_list;
use psl_lexer::List;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn generated_code_preserves_wildcard_fallback() {
    // Parse an in-memory list through the same pure generator used by compile_psl.
    // The production download and environment filters are deliberately excluded.
    let list = List::from_str(
        r#"
// ===BEGIN ICANN DOMAINS===
test
specific.wild.test
deep.branch.wild.test
exact.nested.wild.test
// ===END ICANN DOMAINS===
// ===BEGIN PRIVATE DOMAINS===
*.wild.test
*.nested.wild.test
*.chain.nested.wild.test
!except.wild.test
!except.nested.wild.test
// ===END PRIVATE DOMAINS===
"#,
    )
    .unwrap();
    let generated = compile_list(&list);
    let source = format!(
        r#"
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Type {{ Icann, Private }}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Info {{ pub len: usize, pub typ: Option<Type> }}
mod generated {{ {} }}

#[test]
fn rule_precedence() {{
    let cases = [
        ("wild.test", "test", Some(Type::Icann)),
        ("nested.wild.test", "nested.wild.test", Some(Type::Private)),
        ("other.nested.wild.test", "other.nested.wild.test", Some(Type::Private)),
        ("chain.nested.wild.test", "chain.nested.wild.test", Some(Type::Private)),
        ("other.chain.nested.wild.test", "other.chain.nested.wild.test", Some(Type::Private)),
        ("branch.wild.test", "branch.wild.test", Some(Type::Private)),
        ("other.branch.wild.test", "branch.wild.test", Some(Type::Private)),
        ("deeper.other.branch.wild.test", "branch.wild.test", Some(Type::Private)),
        ("deep.branch.wild.test", "deep.branch.wild.test", Some(Type::Icann)),
        ("specific.wild.test", "specific.wild.test", Some(Type::Icann)),
        ("exact.nested.wild.test", "exact.nested.wild.test", Some(Type::Icann)),
        ("except.wild.test", "wild.test", Some(Type::Private)),
        ("other.except.wild.test", "wild.test", Some(Type::Private)),
        ("except.nested.wild.test", "nested.wild.test", Some(Type::Private)),
        ("site.unknown", "unknown", None),
    ];
    for (name, suffix, typ) in cases {{
        // List::find receives reversed labels after the optional final dot is removed.
        for input in [name.to_owned(), format!("{{}}.", name)] {{
            let bare = input.strip_suffix('.').unwrap_or(&input);
            let actual = generated::lookup(bare.as_bytes().rsplit(|b| *b == b'.'));
            assert_eq!(actual, Info {{ len: suffix.len(), typ }}, "{{}}", input);
            assert_eq!(&bare[bare.len() - actual.len..], suffix, "{{}}", input);
        }}
    }}
}}
"#,
        generated
    );
    let directory = TestDirectory::new();
    let source_path = directory.0.join("lookup.rs");
    let executable = directory.0.join("lookup-tests");
    fs::write(&source_path, source).unwrap();
    let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = Command::new(compiler)
        .arg("--edition=2018")
        .arg("--test")
        .arg(&source_path)
        .arg("-o")
        .arg(&executable)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "generated lookup failed to compile:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(&executable).output().unwrap();
    assert!(
        output.status.success(),
        "generated lookup failed its regressions:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "generated-lookup-{}-{}",
                std::process::id(),
                unique
            ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
