//! Explore/deploy glue and Rholang call templates.

use rcash_chain::node::DeployStatus;
use rcash_chain::rho_expr::{Reply, RhoValue};
use rcash_chain::{ChainError, ChainIdentity};
use rcash_sdk::{Client as RcashClient, DeployOutcome};
use rsure_core::render::quote_str;
use rsure_core::PROJECT_TERM_BUDGET;
use serde_json::Value;

use crate::error::{DecodeKind, Result, SdkError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadSource {
    Explore,
    SignedDeploy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadMeta {
    pub at_height: i64,
    pub block_hash: String,
    pub source: ReadSource,
    pub deploy_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Read<T> {
    pub value: T,
    pub meta: ReadMeta,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Write<T> {
    pub value: T,
    pub receipt: DeployReceipt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeployReceipt {
    pub deploy_id: String,
    pub finalized: bool,
    pub block_hash: Option<String>,
    pub block_number: i64,
    pub genesis_hash: String,
    pub shard_id: String,
    pub term_bytes: usize,
    pub status_text: String,
    pub reply: Option<RhoValue>,
}

fn check_size(term: &str) -> Result<()> {
    if term.len() > PROJECT_TERM_BUDGET {
        return Err(SdkError::TermTooLarge {
            bytes: term.len(),
            budget: PROJECT_TERM_BUDGET,
        });
    }
    Ok(())
}

/// Build an explore-term call to a capability.
pub fn call_term(uri: &str, arm: &str, args: &[String]) -> Result<String> {
    let arm = quote_str(arm)?;
    let args = render_args(args);
    let term = format!(
        "new reply, rl(`rho:registry:lookup`), capabilityCh, resultCh in {{ \
         rl!(`{uri}`, *capabilityCh) | \
         for (capability <- capabilityCh) {{ \
         capability!({arm}{args}, *resultCh) | \
         for (@replyValue <- resultCh) {{ reply!(replyValue) }} }} }}"
    );
    check_size(&term)?;
    Ok(term)
}

/// Build a signed call to a capability. The reply goes to `deployId`.
pub fn call_term_signed(uri: &str, arm: &str, args: &[String]) -> Result<String> {
    let arm = quote_str(arm)?;
    let args = render_args(args);
    let term = format!(
        "new rl(`rho:registry:lookup`), capabilityCh, resultCh, \
         deployerId(`rho:rchain:deployerId`), deployId(`rho:rchain:deployId`) in {{ \
         rl!(`{uri}`, *capabilityCh) | \
         for (capability <- capabilityCh) {{ \
         capability!({arm}{args}, *resultCh) | \
         for (@replyValue <- resultCh) {{ deployId!(replyValue) }} }} }}"
    );
    check_size(&term)?;
    Ok(term)
}

/// Build a Root `resolve` read. SureRoot takes `(key, minVersion, ret)`.
pub fn resolve_term(root: &str, key: &str, min_version: i64) -> Result<String> {
    call_term(root, "resolve", &[quote_str(key)?, min_version.to_string()])
}

/// Build a Root `resolveMany` read.
pub fn resolve_many_term(root: &str, keys: &[String], min_version: i64) -> Result<String> {
    let keys = keys
        .iter()
        .map(|key| quote_str(key).map_err(SdkError::from))
        .collect::<Result<Vec<_>>>()?;
    call_term(
        root,
        "resolveMany",
        &[format!("[{}]", keys.join(", ")), min_version.to_string()],
    )
}

fn render_args(args: &[String]) -> String {
    if args.is_empty() {
        String::new()
    } else {
        format!(", {}", args.join(", "))
    }
}

/// Run a public read and decode its value.
pub async fn explore_value(client: &RcashClient, term: &str) -> Result<(RhoValue, ReadMeta)> {
    let response = client.node().explore(term).await?;
    let first = response
        .expr
        .first()
        .ok_or_else(|| SdkError::decode("explore-deploy", "reply", DecodeKind::Missing))?;
    let value = RhoValue::decode(first)?;
    Ok((
        value,
        ReadMeta {
            at_height: response.block.block_number,
            block_hash: response.block.block_hash,
            source: ReadSource::Explore,
            deploy_id: None,
        },
    ))
}

/// Sign, submit and wait for a deploy.
pub async fn deploy_receipt(client: &RcashClient, term: &str) -> Result<DeployReceipt> {
    check_size(term)?;
    let identity = client
        .signing_policy()
        .identity()
        .ok_or_else(|| SdkError::Manifest("deploy receipt requires pinned D-1 identity".into()))?;
    let outcome = client
        .deploy_term(term)
        .await
        .map_err(|error| match error {
            ChainError::StillUnknown { deploy_id, last } => SdkError::Unknown { deploy_id, last },
            ChainError::DeployNotIncluded {
                deploy_id,
                block_hash,
            } => SdkError::Unknown {
                deploy_id,
                last: format!("deploy not present in claimed block {block_hash}"),
            },
            other => other.into(),
        })?;
    receipt_from_outcome(outcome, identity, term.len())
}

fn receipt_from_outcome(
    outcome: DeployOutcome,
    identity: &ChainIdentity,
    term_bytes: usize,
) -> Result<DeployReceipt> {
    let status_text = outcome.status.status_text();
    let Some(inclusion) = outcome.inclusion.as_ref() else {
        return Err(SdkError::Unknown {
            deploy_id: outcome.deploy_id,
            last: status_text,
        });
    };
    if !outcome.finalized
        || inclusion.shard_id != identity.shard_id
        || inclusion.genesis_hash != Some(identity.genesis_hash)
        || inclusion.block_number < 1
        || inclusion.block_hash.len() != 64
        || !inclusion
            .block_hash
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(SdkError::Unknown {
            deploy_id: outcome.deploy_id,
            last: status_text,
        });
    }
    let block_hash = Some(inclusion.block_hash.clone());
    let block_number = inclusion.block_number;
    if !outcome.is_success() {
        return match &outcome.status {
            DeployStatus::ProcessedWithError { deploy_error, .. } => Err(SdkError::DeployFailed {
                error: deploy_error.clone(),
                block_hash,
            }),
            _ if inclusion.errored => Err(SdkError::DeployFailed {
                error: inclusion
                    .system_deploy_error
                    .clone()
                    .unwrap_or_else(|| "verified deploy error".into()),
                block_hash,
            }),
            _ => Err(SdkError::Unknown {
                deploy_id: outcome.deploy_id,
                last: status_text,
            }),
        };
    }
    let reply = outcome
        .result()
        .and_then(|result| result.first())
        .map(RhoValue::decode)
        .transpose()?;
    Ok(DeployReceipt {
        deploy_id: outcome.deploy_id,
        finalized: true,
        block_hash,
        block_number,
        genesis_hash: identity.genesis_hash.to_hex(),
        shard_id: identity.shard_id.clone(),
        term_bytes,
        status_text,
        reply,
    })
}

/// Decode the protocol `(true, ...)` / `(false, reason)` convention.
pub fn decode_reply(value: &RhoValue) -> Result<Vec<RhoValue>> {
    match Reply::from_value(value)? {
        Reply::Ok(values) => Ok(values),
        Reply::Refused(reason) => Err(SdkError::refused(reason)),
    }
}

pub fn reply_json(receipt: &DeployReceipt) -> Result<Value> {
    let reply = receipt
        .reply
        .as_ref()
        .ok_or_else(|| SdkError::decode("deploy", "reply", DecodeKind::Missing))?;
    let values = decode_reply(reply)?;
    Ok(Value::Array(values.iter().map(RhoValue::to_json).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_receipt_rejects_provisional_or_wrong_chain_inclusion() -> Result<()> {
        use rcash_chain::node::{BlockInfo, VerifiedInclusion};
        use rcash_chain::GenesisHash;

        let genesis = GenesisHash::parse_hex(&"ab".repeat(32))?;
        let identity = ChainIdentity::new(Some("fixture".into()), "/root", genesis)?;
        let status = DeployStatus::ProcessedWithSuccess {
            deploy_result: Vec::new(),
            block: BlockInfo {
                block_hash: "11".repeat(32),
                block_number: 7,
                shard_id: "/root".into(),
                timestamp: 0,
            },
        };
        let inclusion = VerifiedInclusion {
            block_hash: "22".repeat(32),
            block_number: 8,
            shard_id: "/root".into(),
            genesis_hash: Some(genesis),
            errored: false,
            system_deploy_error: None,
        };
        let outcome = DeployOutcome {
            deploy_id: "fixture-deploy".into(),
            status,
            finalized: true,
            inclusion: None,
        };
        assert!(matches!(
            receipt_from_outcome(outcome.clone(), &identity, 3),
            Err(SdkError::Unknown { .. })
        ));
        let mut wrong = outcome.clone();
        wrong.inclusion = Some(VerifiedInclusion {
            genesis_hash: Some(GenesisHash::parse_hex(&"cd".repeat(32))?),
            ..inclusion.clone()
        });
        assert!(matches!(
            receipt_from_outcome(wrong, &identity, 3),
            Err(SdkError::Unknown { .. })
        ));
        let mut errored = outcome.clone();
        errored.inclusion = Some(VerifiedInclusion {
            errored: true,
            ..inclusion.clone()
        });
        assert!(matches!(
            receipt_from_outcome(errored, &identity, 3),
            Err(SdkError::DeployFailed { .. })
        ));
        let verified = receipt_from_outcome(
            DeployOutcome {
                inclusion: Some(inclusion),
                ..outcome
            },
            &identity,
            3,
        )?;
        assert_eq!(verified.block_hash, Some("22".repeat(32)));
        assert_eq!(verified.block_number, 8);
        assert_eq!(verified.genesis_hash, genesis.to_hex());
        Ok(())
    }

    #[test]
    fn resolve_has_three_arguments() {
        let term = resolve_term("rho:id:abc", "component:clock", 1).unwrap();
        assert!(term.contains("\"resolve\", \"component:clock\", 1"));
    }

    #[test]
    fn explore_replies_on_the_private_name() {
        let term = call_term("rho:id:abc", "info", &[]).unwrap();
        assert!(term.starts_with("new reply,"));
        assert!(!term.contains("deployId"));
    }
}
