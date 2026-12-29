use crate::config::Config;
use std::time::Instant;
use taskcode_llm::Usage;

#[derive(Debug, Clone, PartialEq)]
pub enum LimitKind {
    Turns,
    Tokens,
    Cost,
    Time,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("agent limit reached ({kind:?}): {message}")]
pub struct LimitExceeded {
    pub kind: LimitKind,
    pub message: String,
}

pub struct Budget {
    pub max_turns: u32,
    pub max_tokens: u32,
    pub max_cost_usd: f64,
    pub max_time_secs: u64,
    price_in: f64,
    price_out: f64,
    start: Instant,
    pub turns: u32,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cost_usd: f64,
}

impl Budget {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            max_turns: cfg.agent.max_turns,
            max_tokens: cfg.agent.max_tokens,
            max_cost_usd: cfg.agent.max_cost_usd,
            max_time_secs: cfg.agent.max_time_secs,
            price_in: cfg.provider.input_cost_per_mtok,
            price_out: cfg.provider.output_cost_per_mtok,
            start: Instant::now(),
            turns: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
        }
    }

    pub fn record_turn(&mut self) {
        self.turns += 1;
    }

    /// Record usage and return the cost of this call in USD.
    pub fn record_usage(&mut self, usage: &Usage) -> f64 {
        let cost = (usage.input_tokens as f64 / 1_000_000.0) * self.price_in
            + (usage.output_tokens as f64 / 1_000_000.0) * self.price_out;
        self.input_tokens = self.input_tokens.saturating_add(usage.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(usage.output_tokens);
        self.cost_usd += cost;
        cost
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.start.elapsed().as_secs()
    }

    pub fn total_tokens(&self) -> u32 {
        self.input_tokens.saturating_add(self.output_tokens)
    }

    pub fn check(&self) -> Result<(), LimitExceeded> {
        if self.turns >= self.max_turns {
            return Err(LimitExceeded {
                kind: LimitKind::Turns,
                message: format!(
                    "max turns reached ({}). Use /clear or raise [agent] max_turns.",
                    self.max_turns
                ),
            });
        }
        if self.total_tokens() >= self.max_tokens {
            return Err(LimitExceeded {
                kind: LimitKind::Tokens,
                message: format!(
                    "token budget reached ({}/{}). Raise [agent] max_tokens.",
                    self.total_tokens(),
                    self.max_tokens
                ),
            });
        }
        if self.cost_usd >= self.max_cost_usd {
            return Err(LimitExceeded {
                kind: LimitKind::Cost,
                message: format!(
                    "cost limit reached (${:.4}/${:.2}). Raise [agent] max_cost_usd.",
                    self.cost_usd, self.max_cost_usd
                ),
            });
        }
        if self.elapsed_secs() >= self.max_time_secs {
            return Err(LimitExceeded {
                kind: LimitKind::Time,
                message: format!(
                    "time limit reached ({}s/{}s).",
                    self.elapsed_secs(),
                    self.max_time_secs
                ),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        let mut cfg = Config::default();
        cfg.agent.max_turns = 2;
        cfg.agent.max_tokens = 1000;
        cfg.agent.max_cost_usd = 1.0;
        cfg.agent.max_time_secs = 3600;
        cfg.provider.input_cost_per_mtok = 1000.0;
        cfg.provider.output_cost_per_mtok = 2000.0;
        cfg
    }

    #[test]
    fn tracks_turns_tokens_and_cost() {
        let mut b = Budget::from_config(&config());
        assert!(b.check().is_ok());
        b.record_turn();
        b.record_turn();
        assert!(matches!(b.check().unwrap_err().kind, LimitKind::Turns));
    }

    #[test]
    fn enforces_token_and_cost_limits() {
        let mut b = Budget::from_config(&config());
        let cost = b.record_usage(&Usage {
            input_tokens: 600,
            output_tokens: 500,
        });
        assert!((cost - 1.6).abs() < 1e-9);
        assert!(matches!(b.check().unwrap_err().kind, LimitKind::Tokens));
    }
}
