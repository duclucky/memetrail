use super::*;
use crate::{rpc_evidence::EventVerification, token_story};
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VerifyQuery {
    pub mint: Option<String>,
    pub pool: Option<String>,
    pub end_utc: Option<String>,
    pub hours: Option<u8>,
    pub network: Option<String>,
    pub event_id: String,
    pub report_hash: String,
}
impl VerifyQuery {
    pub(crate) fn token(&self) -> token::TokenQuery {
        token::TokenQuery {
            mint: self.mint.clone(),
            pool: self.pool.clone(),
            end_utc: self.end_utc.clone(),
            hours: self.hours,
            network: self.network.clone(),
        }
    }
    pub(crate) fn validate(&self, now: i64) -> Result<(), Fault> {
        self.token().validate(now)?;
        if self.pool.is_none()
            || [&self.event_id, &self.report_hash].iter().any(|s| {
                s.len() != 64
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            })
        {
            return Err(Fault::Input);
        }
        Ok(())
    }
}
pub(super) async fn serve(
    State(reader): State<Arc<Reader>>,
    Query(q): Query<VerifyQuery>,
) -> Result<Json<EventVerification>, Fault> {
    q.validate(Utc::now().timestamp())?;
    let result = token::cached_window(&reader, &q.token())
        .await
        .ok_or(Fault::Changed)??;
    let story = token_story::analyze(&result.history, q.mint.as_deref().ok_or(Fault::Input)?)
        .map_err(|_| Fault::Source)?;
    if story.report_hash != q.report_hash {
        return Err(Fault::Changed);
    }
    let fact = story
        .facts
        .iter()
        .find(|f| f.event_id(&story.mint, &story.pool) == q.event_id)
        .ok_or(Fault::Input)?;
    let amount = if let token_story::Fact::LargeObservedTrade { trade_id, .. } = fact {
        result
            .history
            .replay
            .events
            .iter()
            .find(|t| &t.id == trade_id)
            .map(|t| {
                if t.from_mint == story.mint {
                    t.from_amount.as_str()
                } else {
                    t.to_amount.as_str()
                }
            })
    } else {
        None
    };
    let Some(verifier) = &reader.verifier else {
        return Err(Fault::Source);
    };
    Ok(Json(verifier.verify(&story, fact, amount).await))
}
impl Client {
    pub(crate) async fn verify(&self, q: &VerifyQuery) -> Result<EventVerification, Fault> {
        q.validate(Utc::now().timestamp())?;
        let response = self
            .http
            .get(format!("{}/token/verify", self.origin))
            .query(q)
            .send()
            .await
            .map_err(|_| Fault::Source)?;
        if !response.status().is_success() {
            return Err(
                crate::bounded_json::read(response, crate::bounded_json::ERROR_BYTES)
                    .await
                    .unwrap_or(Fault::Source),
            );
        }
        let v: EventVerification =
            crate::bounded_json::read(response, crate::bounded_json::READER_BYTES)
                .await
                .map_err(|_| Fault::Source)?;
        if v.event_id != q.event_id
            || v.report_hash != q.report_hash
            || Some(&v.mint) != q.mint.as_ref()
            || Some(&v.pool) != q.pool.as_ref()
        {
            return Err(Fault::Source);
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn expired_report_never_triggers_a_market_refetch() {
        let reader = Arc::new(super::super::synthetic_cached_reader());
        let end = (Utc::now().timestamp() / crate::replay::HOUR) * crate::replay::HOUR;
        let q = VerifyQuery {
            mint: Some(crate::domain::WSOL.into()),
            pool: Some(crate::domain::USDC_MINT.into()),
            end_utc: DateTime::from_timestamp(end, 0)
                .map(|t| t.format("%Y-%m-%dT%H:%M").to_string()),
            hours: Some(6),
            network: Some("solana".into()),
            event_id: "a".repeat(64),
            report_hash: "b".repeat(64),
        };
        let result =
            tokio::time::timeout(Duration::from_millis(200), serve(State(reader), Query(q)))
                .await
                .unwrap();
        assert_eq!(result.unwrap_err(), Fault::Changed);
    }
}
