//! `exemplar seal`: the tester seals a test file when it's done; any later
//! edit (by the coder, say) breaks the seal and the gate reports it.
//!
//! The hash ignores whitespace, so a formatter's re-indent doesn't break it,
//! but format before sealing: quote or comma changes do.

use sha2::{Digest, Sha256};

pub const SEAL_MARK: &str = "exemplar:sealed";

fn body(content: &str) -> String {
    content.lines().filter(|l| !l.contains(SEAL_MARK)).collect::<String>().chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn digest(content: &str) -> String {
    Sha256::digest(body(content).as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect()
}

/// The file with a fresh seal line at the top (replacing any old one).
pub fn seal(content: &str) -> String {
    let rest: Vec<&str> = content.lines().filter(|l| !l.contains(SEAL_MARK)).collect();
    let mut out = format!(
        "// {SEAL_MARK} {} - written from the spec by the tester; editing this file breaks the seal.\n",
        digest(content)
    );
    out.push_str(&rest.join("\n"));
    if content.ends_with('\n') {
        out.push('\n');
    }
    out
}

#[derive(Debug, PartialEq, Eq)]
pub enum SealState {
    Unsealed,
    Intact,
    Broken,
}

pub fn check(content: &str) -> SealState {
    let Some(line) = content.lines().find(|l| l.contains(SEAL_MARK)) else { return SealState::Unsealed };
    let recorded = line.split(SEAL_MARK).nth(1).and_then(|s| s.split_whitespace().next()).unwrap_or("");
    if recorded == digest(content) {
        SealState::Intact
    } else {
        SealState::Broken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_survives_whitespace_but_not_edits() {
        let sealed = seal("it('x', () => {\n  expect(1).toBe(1);\n});\n");
        assert_eq!(check(&sealed), SealState::Intact);
        assert_eq!(check(&sealed.replace("  expect", "\t\texpect")), SealState::Intact);
        assert_eq!(check(&sealed.replace("toBe(1)", "toBe(2)")), SealState::Broken);
        assert_eq!(check("it('x')"), SealState::Unsealed);
        assert_eq!(seal(&sealed), sealed);
    }
}
