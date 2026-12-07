mod engine;

pub use engine::{Engine, MoveCheck};
use gram::lexicon::Zipf;
use gram::rules::Rules;
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn json(value: &impl Serialize) -> Result<String, JsError> {
    serde_json::to_string(value).map_err(|e| JsError::new(&e.to_string()))
}

fn rules(text: &str) -> Result<Rules, JsError> {
    text.parse::<Rules>()
        .map_err(|e| JsError::new(&e.to_string()))
}

fn zipf(x: f32) -> Result<Zipf, JsError> {
    Zipf::new(x).map_err(|e| JsError::new(&e.to_string()))
}

fn checked<T: Serialize>(r: Result<T, String>) -> Result<String, JsError> {
    r.map_err(|e| JsError::new(&e)).and_then(|v| json(&v))
}

/// Every method returns JSON text.
#[wasm_bindgen]
pub struct Gram(Engine);

#[wasm_bindgen]
impl Gram {
    #[wasm_bindgen(constructor)]
    pub fn new(tsv: &str) -> Gram {
        Gram(Engine::new(tsv))
    }

    pub fn words(&self) -> usize {
        self.0.words()
    }

    pub fn solve(
        &self,
        from: &str,
        to: &str,
        rule_text: &str,
        min_zipf: f32,
    ) -> Result<String, JsError> {
        checked(self.0.solve(from, to, rules(rule_text)?, zipf(min_zipf)?))
    }

    pub fn puzzle(&self, tier: &str, len: usize, seed: u32) -> Result<String, JsError> {
        checked(self.0.puzzle(tier, len, u64::from(seed)))
    }

    pub fn check_move(&self, current: &str, next: &str) -> Result<String, JsError> {
        json(&self.0.check_move(current, next))
    }

    pub fn ladder(&self, from: &str, to: &str) -> Result<String, JsError> {
        checked(self.0.ladder(from, to))
    }

    pub fn percolation(&self, rule_text: &str) -> Result<String, JsError> {
        json(&self.0.percolation(rules(rule_text)?))
    }
}
