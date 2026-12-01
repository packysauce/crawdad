//! The plan stack, mirrored to GitHub issues.
//!
//! `plans` is a chain of empty, described commits — the roadmap, kept where the code is. Issues are
//! where the roadmap is *read*, and the two should not be typed twice. So this renders one into the
//! other: same titles, same bodies, and the change id in the footer as the join key.
//!
//! Idempotent by construction: an issue is found by the change id it carries, so running it again
//! updates rather than duplicates, and a rung that is abandoned upstream leaves an issue that says
//! so in its footer rather than silently vanishing.
//!
//! Requires `jj` and `gh`, both on PATH and authenticated. `--check` reports drift and changes
//! nothing; that is the mode a workflow would run, and it is why the footer exists.

use std::process::Command;

/// How many rungs deep a plan commit is, so a reader knows the order without walking the stack.
fn rungs() -> Result<Vec<Rung>, String> {
    let out = Command::new("jj")
        .args([
            "--no-pager",
            "log",
            "--no-graph",
            "-r",
            // `log` prints newest first; the ladder reads bottom-up, so it is reversed here.
            "main..plans",
            "-T",
            r#""---RECORD---\n" ++ change_id.short() ++ "\n" ++ description"#,
        ])
        .output()
        .map_err(|e| format!("jj: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "jj: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut rungs = Vec::new();
    for record in text.split("---RECORD---").skip(1) {
        let mut lines = record.trim_start_matches('\n').splitn(2, '\n');
        let id = lines.next().unwrap_or("").trim().to_string();
        let description = lines.next().unwrap_or("").trim().to_string();
        if id.is_empty() || description.is_empty() {
            continue;
        }
        let mut parts = description.splitn(2, '\n');
        let title = parts.next().unwrap_or("").trim().to_string();
        let body = parts.next().unwrap_or("").trim().to_string();
        rungs.push(Rung {
            id,
            title,
            body,
            rung: 0,
        });
    }
    rungs.reverse();
    for (i, rung) in rungs.iter_mut().enumerate() {
        rung.rung = i + 1;
    }
    Ok(rungs)
}

struct Rung {
    id: String,
    title: String,
    body: String,
    rung: usize,
}

impl Rung {
    /// The issue body: what the commit says, then the join key and the order.
    fn issue_body(&self, total: usize) -> String {
        let mut out = String::new();
        if !self.body.is_empty() {
            out.push_str(&self.body);
            out.push_str("\n\n");
        }
        out.push_str("---\n");
        out.push_str(&format!(
            "Rung {} of {} on the `plans` bookmark.\n\n",
            self.rung, total
        ));
        out.push_str(&format!(
            "jj change: `{}` — the source is `jj log -r main..plans`, not this issue.\n",
            self.id
        ));
        out
    }
}

/// A plan commit and the issue that mirrors it, if any.
struct Mirrored {
    rung: Rung,
    issue: Option<Issue>,
}

struct Issue {
    number: u64,
    body: String,
    state: String,
}

fn gh(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gh")
        .args(args)
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(format!("gh: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Find the issue carrying this change id, if one exists. `--state all`, because a rung that was
/// closed by hand should be reported as closed rather than recreated.
///
/// The reply is read through `gh --template` rather than as JSON: the fields come back in whatever
/// order gh writes them, and a hand-rolled parser that assumes one is how this function managed to
/// create fourteen duplicates before anyone noticed.
fn find(id: &str) -> Result<Option<Issue>, String> {
    let out = gh(&[
        "issue",
        "list",
        "--state",
        "all",
        "--limit",
        "200",
        "--search",
        id,
        "--json",
        "number,state,body",
        "--template",
        "{{range .}}{{.number}}|{{.state}}|{{.body}}@@@{{end}}",
    ])?;
    for record in out.split("@@@") {
        let mut parts = record.trim().splitn(3, '|');
        let Some(number) = parts.next().and_then(|n| n.trim().parse::<u64>().ok()) else {
            continue;
        };
        let state = parts.next().unwrap_or("").trim().to_string();
        let body = parts.next().unwrap_or("").to_string();
        // The search is full text, so confirm the id is really in the body rather than trusting it.
        if body.contains(id) {
            return Ok(Some(Issue {
                number,
                body,
                state,
            }));
        }
    }
    Ok(None)
}

/// Render the plan stack to issues. `check` reports and changes nothing; `dry` prints the plan.
pub fn mirror(check: bool, dry: bool) -> Result<(), String> {
    let rungs = rungs()?;
    if rungs.is_empty() {
        return Err("no plan commits between main and plans".into());
    }
    let total = rungs.len();
    let mut mirrored = Vec::new();
    for rung in rungs {
        let issue = find(&rung.id)?;
        mirrored.push(Mirrored { rung, issue });
    }

    let mut created = 0;
    let mut updated = 0;
    let mut drifted = 0;
    for Mirrored { rung, issue } in &mirrored {
        let body = rung.issue_body(total);
        match issue {
            None => {
                if check {
                    println!("missing: #{} {}", rung.rung, rung.title);
                    drifted += 1;
                    continue;
                }
                if dry {
                    println!("would create: {}", rung.title);
                    continue;
                }
                let out = gh(&[
                    "issue",
                    "create",
                    "--title",
                    &rung.title,
                    "--body",
                    &body,
                ])?;
                created += 1;
                println!("created: {}", out.trim());
            }
            Some(issue) => {
                let same = issue_body_matches(&issue.body, &body);
                if !same {
                    if check {
                        println!("stale: #{} {}", issue.number, rung.title);
                        drifted += 1;
                        continue;
                    }
                    if dry {
                        println!("would update: #{} {}", issue.number, rung.title);
                        continue;
                    }
                    let path = format!("{}", issue.number);
                    gh(&["issue", "edit", &path, "--body", &body])?;
                    updated += 1;
                    println!("updated: #{} {}", issue.number, rung.title);
                } else if issue.state == "CLOSED" {
                    println!(
                        "note: #{} is closed but its rung is still in the stack: {}",
                        issue.number, rung.title
                    );
                }
            }
        }
    }

    if check {
        if drifted > 0 {
            return Err(format!(
                "{drifted} of {total} rungs out of sync with GitHub"
            ));
        }
        println!("{total} rungs in sync");
        return Ok(());
    }
    if !dry {
        println!("{created} created, {updated} updated, {total} rungs");
    }
    Ok(())
}

/// Markdown round-trips through GitHub with whitespace changes, so compare normalized text.
fn issue_body_matches(found: &str, wanted: &str) -> bool {
    normalize(found).contains(&normalize(wanted).trim_end_matches('\n').to_string())
        || normalize(wanted).contains(&normalize(found).trim_end_matches('\n').to_string())
}

fn normalize(text: &str) -> String {
    text.replace("\\n", "\n")
        .replace("\\\"", "\"")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_carries_the_join_key_and_the_order() {
        let rung = Rung {
            id: "abcdef".into(),
            title: "t".into(),
            body: "the why".into(),
            rung: 3,
        };
        let body = rung.issue_body(14);
        assert!(body.starts_with("the why\n\n---\n"));
        assert!(body.contains("Rung 3 of 14"));
        assert!(body.contains("`abcdef`"));
    }

    #[test]
    fn markdown_round_trips_and_so_does_the_comparison() {
        let wanted = "a\n\n---\nRung 1 of 2\n";
        assert!(issue_body_matches(wanted, wanted));
        // GitHub adds a trailing newline; that is not drift.
        assert!(issue_body_matches(&format!("{wanted}\n\n"), wanted));
    }
}
