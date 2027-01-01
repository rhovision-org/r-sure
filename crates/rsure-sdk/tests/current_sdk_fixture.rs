//! Exact current-node SDK signing/receipt smoke. The registered capabilities are
//! deliberately synthetic counters, not an r-sure insurance installation.
use std::collections::BTreeMap;

use rcash_chain::node::pool::{DiscoveryMode, PoolOptions};
use rcash_chain::node::NodeClient;
use rcash_chain::rho_expr::RhoValue;
use rcash_chain::{ChainIdentity, GenesisHash, KeyPair};
use rcash_sdk::Client as RcashClient;
use rsure_core::{ComponentKey, Manifest};
use rsure_sdk::{Client, SdkError};
use serde_json::{json, Value};

type Error = Box<dyn std::error::Error>;

fn required(name: &str) -> Result<String, Error> {
    std::env::var(name)
        .map_err(|error| format!("{name} required for isolated SDK fixture: {error}").into())
}

fn fixture_term() -> String {
    let keys = ComponentKey::ALL;
    let mut names = vec![
        "Root".to_string(),
        "rootCh".to_string(),
        "counter".to_string(),
    ];
    let mut bodies = vec!["counter!(0)".to_string()];
    let mut reads = Vec::new();
    let mut entries = Vec::new();
    let mut reply = vec!["rootUri".to_string()];
    for (i, key) in keys.iter().enumerate() {
        names.extend([format!("Cap{i}"), format!("uriCh{i}")]);
        if *key == ComponentKey::Clock {
            bodies.push(format!(
                r#"contract Cap{i}(@"value", ret) = {{ for (@v <<- counter) {{ ret!((true, v)) }} }} |
                contract Cap{i}(@"step", ret) = {{ for (@v <- counter) {{ counter!(v + 1) | ret!((true, v + 1)) }} }}"#
            ));
        } else {
            bodies.push(format!(
                r#"contract Cap{i}(@"value", ret) = {{ ret!((true, {i})) }}"#
            ));
        }
        bodies.push(format!("rs!(bundle+{{*Cap{i}}}, *uriCh{i})"));
        reads.push(format!("@uri{i} <- uriCh{i}"));
        entries.push(format!(
            r#""{}": {{"uri": uri{i}, "version": 1}}"#,
            key.as_str()
        ));
        reply.push(format!("uri{i}"));
    }
    bodies.push(format!(
        r#"for ({}) {{
          contract Root(@"resolveMany", @keys, @minVersion, ret) = {{
            if (minVersion == 1) {{ ret!((true, {{{}}})) }}
            else {{ ret!((false, "version")) }}
          }} |
          rs!(bundle+{{*Root}}, *rootCh) |
          for (@rootUri <- rootCh) {{ deployId!([{}]) }}
        }}"#,
        reads.join("; "),
        entries.join(", "),
        reply.join(", ")
    ));
    format!(
        "new rs(`rho:registry:insertArbitrary`), deployId(`rho:rchain:deployId`), {} in {{ {} }}",
        names.join(", "),
        bodies.join(" | ")
    )
}

#[tokio::test]
#[ignore = "requires the exact archived Rholo in a disposable loopback-only namespace"]
async fn reviewed_installation_and_exact_sdk_receipt_on_current_node() -> Result<(), Error> {
    let url = required("RSURE_FIXTURE_NODE")?;
    assert_eq!(url, "http://127.0.0.1:40403", "local synthetic node only");
    let genesis = GenesisHash::parse_hex(&required("RSURE_FIXTURE_GENESIS")?)?;
    let fixture_key = || -> Result<KeyPair, Error> {
        Ok(KeyPair::from_secret_hex(&required("RSURE_FIXTURE_KEY")?)?)
    };
    let options = PoolOptions {
        shard_id: "/root".into(),
        discovery: DiscoveryMode::Disabled,
        ..PoolOptions::default()
    };
    let node = NodeClient::new_with_options(url.as_str(), options)?;
    let status = node.seed_status().await?;
    let network = status["networkId"].as_str().ok_or("network ID")?;
    assert_ne!(network, "testnet-b8ff68fc33437e42");
    assert_eq!(status["shardId"], "/root");
    let identity = ChainIdentity::new(Some(network.into()), "/root", genesis)?;
    let installer = RcashClient::with_node(node, Some(fixture_key()?))
        .with_shard("/root")
        .with_network_identity(identity.clone())
        .with_phlo(4_000_000, 1);
    let installed = installer.deploy_term(&fixture_term()).await?;
    assert!(installed.is_success(), "{:?}", installed.status);
    let proof = installed
        .inclusion
        .as_ref()
        .ok_or("verified fixture inclusion")?;
    assert_eq!(proof.genesis_hash, Some(genesis));
    let result = installed.result().ok_or("result")?;
    let returned = RhoValue::decode(result.first().ok_or("reply")?)?.to_json();
    let values = returned.as_array().ok_or("URI list array")?;
    assert_eq!(values.len(), ComponentKey::ALL.len() + 1);
    let mut components: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (i, component) in ComponentKey::ALL.iter().enumerate() {
        let uri = values[i + 1].as_str().ok_or("registered URI")?;
        let slots = components
            .entry(component.manifest_file().into())
            .or_default();
        slots.resize(
            slots.len().max(component.manifest_index() + 1),
            String::new(),
        );
        slots[component.manifest_index()] = uri.into();
    }
    let document = json!({
        "root_uri": values[0].as_str().ok_or("fixture root URI")?,
        "components": components,
        "chainIdentity": {"networkId": network, "shardId": "/root", "genesisHash": genesis.to_hex()}
    });
    let reader = |doc: &Value| Manifest::from_json(&doc.to_string());
    let sdk = Client::new(&url, reader(&document)?, fixture_key()?)?;
    assert_eq!(
        sdk.verify_installation().await?.len(),
        ComponentKey::ALL.len()
    );

    let mut stale = document.clone();
    stale["chainIdentity"]["genesisHash"] = json!("ff".repeat(32));
    assert_ne!(
        stale["chainIdentity"]["genesisHash"],
        document["chainIdentity"]["genesisHash"]
    );
    let stale_sdk = Client::new(&url, reader(&stale)?, fixture_key()?)?;
    assert!(matches!(
        stale_sdk
            .write_component(ComponentKey::Clock, "step", &[])
            .await,
        Err(SdkError::Manifest(_))
    ));

    let mut wrong_root_mapping = document.clone();
    let a = document["components"]["01_kernel.rho"][0].clone();
    let b = document["components"]["01_kernel.rho"][1].clone();
    wrong_root_mapping["components"]["01_kernel.rho"][0] = b;
    wrong_root_mapping["components"]["01_kernel.rho"][1] = a;
    let wrong_sdk = Client::new(&url, reader(&wrong_root_mapping)?, fixture_key()?)?;
    assert!(matches!(
        wrong_sdk
            .write_component(ComponentKey::Clock, "step", &[])
            .await,
        Err(SdkError::Manifest(_))
    ));

    let initial = sdk
        .read_component(ComponentKey::Clock, "value", &[])
        .await?
        .value;
    assert_eq!(initial, json!([true, 0]), "refused manifests did not write");
    let written = sdk
        .write_component(ComponentKey::Clock, "step", &[])
        .await?;
    assert_eq!(written.value, json!([1]));
    assert!(written.receipt.finalized);
    assert_eq!(written.receipt.genesis_hash, genesis.to_hex());
    assert_eq!(written.receipt.shard_id, "/root");
    assert!(written.receipt.block_number > 0);
    assert_eq!(
        written
            .receipt
            .block_hash
            .as_ref()
            .ok_or("block hash")?
            .len(),
        64
    );
    let stored = sdk
        .read_component(ComponentKey::Clock, "value", &[])
        .await?
        .value;
    assert_eq!(stored, json!([true, 1]));
    println!(
        "{}",
        json!({
            "scope": "synthetic registry/counter; no insurance or public installation",
            "node_source": required("RSURE_FIXTURE_NODE_COMMIT")?,
            "node_digest": required("RSURE_FIXTURE_NODE_DIGEST")?,
            "candidate": required("RSURE_FIXTURE_SDK_COMMIT")?,
            "genesis": genesis.to_hex(),
            "deploy_id": written.receipt.deploy_id,
            "block_hash": written.receipt.block_hash,
            "block_number": written.receipt.block_number,
            "receipt_verified": true
        })
    );
    Ok(())
}
