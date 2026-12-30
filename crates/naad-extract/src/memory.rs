use naad_core::{MemoryHit, Store};
use serde::Serialize;

#[derive(Serialize)]
pub struct AskResponse {
    pub answer: String,
    pub citations: Vec<MemoryHit>,
}

pub fn ask_naad(store: &Store, question: &str) -> anyhow::Result<AskResponse> {
    let hits = store.search_memory(question, 6)?;
    if hits.is_empty() {
        return Ok(AskResponse {
            answer: "I could not find anything in your local memory about that yet.".into(),
            citations: vec![],
        });
    }
    let mut answer = format!("Here is what I found for “{question}”:\n\n");
    for h in &hits {
        answer.push_str(&format!(
            "- **{}** [{}]: {}\n",
            h.occurred_at.format("%Y-%m-%d %H:%M"),
            h.source.as_str(),
            h.snippet
        ));
    }
    Ok(AskResponse {
        answer,
        citations: hits,
    })
}
