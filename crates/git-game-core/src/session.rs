use crate::{
    agent::{Hint, Tier},
    cli::{self, Outcome, OutputHighlight, OutputStyle},
    engine::{DomainEvent, RepoState, Resolution},
    levels::{MISSIONS, Mission},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub steps: u32,
    pub mistakes: u32,
    pub destructive: u32,
    pub undos: u32,
    pub hint_cost: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub input: String,
    pub response: String,
    pub highlights: Vec<OutputHighlight>,
    pub failed: bool,
}

pub struct Session {
    mission: Mission,
    baseline: RepoState,
    repo: RepoState,
    undo: Vec<RepoState>,
    redo: Vec<RepoState>,
    log: Vec<Entry>,
    stats: Stats,
}
impl Session {
    pub fn new(mission: Mission) -> Self {
        let baseline = mission.seed();
        Self {
            mission,
            repo: baseline.clone(),
            baseline,
            undo: vec![],
            redo: vec![],
            log: vec![],
            stats: Stats::default(),
        }
    }
    pub fn repo(&self) -> &RepoState {
        &self.repo
    }
    pub fn mission(&self) -> Mission {
        self.mission
    }
    pub fn log(&self) -> &[Entry] {
        &self.log
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn checks(&self) -> [bool; 3] {
        self.mission.checks(&self.repo, &self.baseline)
    }
    pub fn solved(&self) -> bool {
        self.checks().into_iter().all(|check| check)
    }
    pub fn stars(&self) -> u8 {
        if !self.solved() {
            return 0;
        }
        let waste = self.stats.steps.saturating_sub(self.mission.brief().par);
        let cost = waste
            + self.stats.mistakes
            + self.stats.hint_cost
            + self.stats.undos
            + 2 * self.stats.destructive;
        match cost {
            0 => 3,
            1..=4 => 2,
            _ => 1,
        }
    }
    pub fn execute(&mut self, input: &str) -> Result<Outcome, String> {
        self.transact(input, |repo, mission| cli::run(repo, mission, input))
    }
    pub fn edit(&mut self, path: &str, text: &str) -> Result<Outcome, String> {
        self.transact(&format!("edit {path}"), |repo, _| {
            repo.edit(path, text)?;
            Ok(Outcome::event(
                format!("Saved {path}. Stage the file when it is ready."),
                DomainEvent::FileEdited(path.into()),
            ))
        })
    }
    pub fn resolve(&mut self, path: &str, choice: Resolution) -> Result<Outcome, String> {
        self.transact(
            &format!("resolve {path} {}", format!("{choice:?}").to_lowercase()),
            |repo, _| cli::resolve(repo, path, choice),
        )
    }
    fn transact(
        &mut self,
        input: &str,
        run: impl FnOnce(&mut RepoState, Mission) -> Result<Outcome, String>,
    ) -> Result<Outcome, String> {
        let was_solved = self.solved();
        let mut next = self.repo.clone();
        match run(&mut next, self.mission) {
            Ok(mut out) => {
                if self.repo != next {
                    self.undo.push(std::mem::replace(&mut self.repo, next));
                    self.redo.clear();
                    self.stats.steps += 1;
                } else if !out.events.is_empty() && !out.events.contains(&DomainEvent::TestsPassed)
                {
                    self.stats.mistakes += 1;
                }
                if out.destructive {
                    self.stats.destructive += 1;
                }
                if !was_solved && self.solved() {
                    let stars = self.stars();
                    out.events.push(DomainEvent::LevelSolved(stars));
                    out.text.push('\n');
                    out.highlight(
                        &format!("RESCUE COMPLETE · {stars}/3 stars"),
                        OutputStyle::Success,
                    );
                }
                self.record(input, &out.text, &out.highlights, false);
                Ok(out)
            }
            Err(err) => {
                self.stats.mistakes += 1;
                self.record(input, &err, &[], true);
                Err(err)
            }
        }
    }
    fn record(
        &mut self,
        input: &str,
        response: &str,
        highlights: &[OutputHighlight],
        failed: bool,
    ) {
        self.log.push(Entry {
            input: input.into(),
            response: response.into(),
            highlights: highlights.to_vec(),
            failed,
        });
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        let Some(prior) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.repo, prior));
        self.stats.undos += 1;
        self.record(
            "Undo",
            "Restored the previous repository state.",
            &[],
            false,
        );
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.repo, next));
        self.record("Redo", "Restored the next repository state.", &[], false);
        true
    }
    pub fn reset(&mut self) {
        *self = Self::new(self.mission);
    }
    pub fn hint(&mut self, tier: Tier) -> Hint {
        self.stats.hint_cost += tier.cost();
        crate::agent::advise(self, tier)
    }
}

#[derive(Default)]
pub struct Campaign {
    best: [u8; MISSIONS.len()],
    pub unlock_all: bool,
}
impl Campaign {
    pub fn best(&self, mission: Mission) -> u8 {
        self.best[mission.index()]
    }
    pub fn unlocked(&self, mission: Mission) -> bool {
        self.unlock_all
            || mission.index() == 0
            || self.best[mission.index() - 1] > 0
            || self.best(mission) > 0
    }
    pub fn record(&mut self, session: &Session) {
        let best = &mut self.best[session.mission.index()];
        *best = (*best).max(session.stars());
    }
}
