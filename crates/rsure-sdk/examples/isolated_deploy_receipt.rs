//! A test-only driver for the current insurance campaign. Every Rholang term
//! uses D-1 and a verified receipt; the Python harness never reimplements signing.
use std::io::{self, Read};

use rcash_chain::node::pool::{DiscoveryMode, PoolOptions};
use rcash_chain::node::{DeployStatus, NodeClient};
use rcash_chain::{ChainIdentity, GenesisHash, KeyPair};
use rcash_sdk::Client;
use rsure_core::{ComponentKey, Manifest};
use rsure_sdk::Client as SureClient;
use serde_json::json;

type Error = Box<dyn std::error::Error>;

fn required(name: &str) -> Result<String, Error> {
    std::env::var(name)
        .map_err(|error| format!("{name} required for isolated campaign: {error}").into())
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let url = required("RSURE_CURRENT_NODE")?;
    assert_eq!(url, "http://127.0.0.1:40403");
    let genesis = GenesisHash::parse_hex(&required("RSURE_CURRENT_GENESIS")?)?;
    let network = required("RSURE_CURRENT_NETWORK")?;
    assert!(!network.starts_with("testnet") && !network.starts_with("playground"));
    let identity = ChainIdentity::new(Some(network.clone()), "/root", genesis)?;
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, path] = arguments.as_slice() {
        if mode != "--verify-manifest" {
            return Err("unknown isolated driver mode".into());
        }
        let manifest = Manifest::from_json(&std::fs::read_to_string(path)?)?;
        let reviewed = manifest
            .chain_identity()
            .ok_or("missing actual installation identity")?;
        assert_eq!(reviewed.network_id, network);
        assert_eq!(reviewed.shard_id, "/root");
        assert_eq!(reviewed.genesis_hash, genesis.to_hex());
        let root = manifest.root_uri().to_owned();
        let client = SureClient::reader(&url, manifest)?;
        let components = client.verify_installation().await?;
        assert_eq!(components.len(), ComponentKey::ALL.len());
        println!(
            "{}",
            json!({
                "rootUri": root,
                "genesisHash": genesis.to_hex(),
                "shardId": "/root",
                "verifiedComponents": components.len(),
            })
        );
        return Ok(());
    }
    if !arguments.is_empty() {
        return Err("unknown isolated driver arguments".into());
    }
    let options = PoolOptions {
        shard_id: "/root".into(),
        discovery: DiscoveryMode::Disabled,
        ..PoolOptions::default()
    };
    let node = NodeClient::new_with_options(url.as_str(), options)?;
    let status = node.seed_status().await?;
    assert_eq!(status["networkId"].as_str(), Some(network.as_str()));
    assert_eq!(status["shardId"], "/root");

    let limit: i64 = required("RSURE_CURRENT_PHLO_LIMIT")?.parse()?;
    let price: i64 = required("RSURE_CURRENT_PHLO_PRICE")?.parse()?;
    assert!(limit > 0 && price > 0);
    let plan = node.plan_write_checked(price, Some(&identity)).await?;
    assert_eq!(plan.base, url);
    assert_eq!(plan.genesis_hash, Some(genesis));
    let key = KeyPair::from_secret_hex(&required("RSURE_CURRENT_SIGNER")?)?;
    let client = Client::with_node(node, Some(key))
        .with_shard("/root")
        .with_network_identity(identity.clone())
        .with_phlo(limit, price);
    let mut term = String::new();
    io::stdin().read_to_string(&mut term)?;
    let outcome = client.deploy_term(&term).await?;
    if !outcome.is_success() {
        let reason = match &outcome.status {
            DeployStatus::ProcessedWithError { deploy_error, .. } => deploy_error.clone(),
            _ => outcome
                .inclusion
                .as_ref()
                .and_then(|proof| proof.system_deploy_error.clone())
                .unwrap_or_else(|| outcome.status.status_text()),
        };
        return Err(format!(
            "deploy {} did not produce a verified successful receipt: {reason}",
            outcome.deploy_id
        )
        .into());
    }
    let inclusion = outcome
        .inclusion
        .as_ref()
        .ok_or("missing verified inclusion")?;
    assert!(outcome.finalized && !inclusion.errored);
    assert_eq!(inclusion.genesis_hash, Some(genesis));
    assert_eq!(inclusion.shard_id, identity.shard_id);
    assert!(inclusion.block_number > 0);
    let result = outcome.result().ok_or("missing verified result")?;
    println!(
        "{}",
        json!({
            "deployId": outcome.deploy_id,
            "genesisHash": genesis.to_hex(),
            "shardId": inclusion.shard_id,
            "blockHash": inclusion.block_hash,
            "blockNumber": inclusion.block_number,
            "finalized": true,
            "errored": false,
            "result": result
        })
    );
    Ok(())
}
