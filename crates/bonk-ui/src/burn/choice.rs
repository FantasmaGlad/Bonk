use bonk_ops::job::{BurnOptions, BurnRefusal};

use super::BurnState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Speed,
    Copies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Entry(Entry),
    Burn(BurnRefusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub options: BurnOptions,
    pub copies: u16,
    pub verify: bool,
}

impl BurnState {
    pub fn choice(&self) -> Result<Choice, Entry> {
        Ok(Choice {
            options: BurnOptions {
                erase: self.erase,
                test: self.test,
                speed: number(&self.speed, Entry::Speed)?,
            },
            copies: number(&self.copies, Entry::Copies)?.unwrap_or(1),
            verify: self.verify,
        })
    }

    #[must_use]
    pub fn refusal(&self, disc: Option<&str>) -> Option<Refusal> {
        match self.choice() {
            Err(entry) => Some(Refusal::Entry(entry)),
            Ok(choice) => BurnRefusal::of(choice.options, choice.copies, disc).map(Refusal::Burn),
        }
    }
}

fn number(typed: &str, entry: Entry) -> Result<Option<u16>, Entry> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    typed.parse().map(Some).map_err(|_| entry)
}
