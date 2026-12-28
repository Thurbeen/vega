use std::collections::BTreeSet;
use std::io::{BufRead, Write};

use crate::checks::{self, Check, Gap};
use crate::core::Programs;
use crate::fleet::Client;

#[derive(Debug)]
pub struct Setup<'a> {
    pub client: &'a Client,
    pub parent: &'a str,
    pub guessed: bool,
    pub programs: Programs,
}

impl Setup<'_> {
    fn look(&self) -> Vec<Check> {
        checks::look(self.client, self.parent, self.guessed, &self.programs).checks
    }

    pub fn run(
        &self,
        asks: bool,
        answers: &mut impl BufRead,
        out: &mut impl Write,
    ) -> Result<String, String> {
        let written = |why: std::io::Error| why.to_string();
        let mut refused: BTreeSet<Gap> = BTreeSet::new();
        let mut found = self.look();
        for check in &found {
            let mark = if check.ok { "ok     " } else { "missing" };
            writeln!(out, "{mark}  {}: {}", check.title, check.detail).map_err(written)?;
        }
        loop {
            let fixable = |check: &&Check| {
                asks && !check.ok && check.can_fix && !refused.contains(&check.gap)
            };
            let Some(next) = found.iter().find(fixable) else {
                break;
            };
            let gap = next.gap;
            write!(
                out,
                "\n{}\nVEGA can do this: {}\nDo it now? [y/N] ",
                next.detail, next.command
            )
            .and_then(|()| out.flush())
            .map_err(written)?;
            let mut said = String::new();
            answers.read_line(&mut said).map_err(written)?;
            refused.insert(gap);
            if !["y", "yes"].contains(&said.trim().to_lowercase().as_str()) {
                continue;
            }
            let fixed = checks::fix(
                self.client,
                self.parent,
                gap,
                self.guessed,
                "claude",
                &self.programs,
            );
            match fixed {
                Ok(()) => writeln!(out, "Done."),
                Err(why) => writeln!(out, "That did not work: {why}"),
            }
            .map_err(written)?;
            found = self.look();
        }
        let missing: Vec<String> = found
            .iter()
            .filter(|check| !check.ok)
            .map(Check::lack)
            .collect();
        if missing.is_empty() {
            Ok("Everything VEGA needs is here.".to_owned())
        } else {
            Err(missing.join("\n"))
        }
    }
}
