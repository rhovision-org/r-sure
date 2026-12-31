//! Connected r-sure client over the r-cash signed-deploy client.

use std::collections::BTreeMap;
use std::sync::Mutex;

use rcash_chain::node::pool::{DiscoveryMode, PoolOptions};
use rcash_chain::node::{DeployStatus, NodeClient};
use rcash_chain::rho_expr::RhoValue;
use rcash_chain::{ChainIdentity, GenesisHash, KeyPair};
use rcash_sdk::Client as RcashClient;
use rsure_core::{ComponentKey, Manifest};
use serde_json::Value;

use crate::error::{DecodeKind, Result, SdkError};
use crate::wire::{self, Read, Write};

const TESTNET_NODE: &str = "https://testnet.rhobot.net";
const TESTNET_NETWORK: &str = "testnet-b8ff68fc33437e42";
const TESTNET_GENESIS: &str =
    "b8ff68fc33437e42528a340d8e69b13ccc4fc6be25b6bb8848362d7e77e38919";

fn reviewed_identity(base: &str, manifest: &Manifest) -> Result<Option<ChainIdentity>> {
    let Some(identity) = manifest.chain_identity() else {
        return Ok(None);
    };
    let current_public = base.trim_end_matches('/') == TESTNET_NODE;
    if (current_public || identity.network_id == TESTNET_NETWORK)
        && (!current_public
            || identity.network_id != TESTNET_NETWORK
            || identity.shard_id != "/testnet"
            || identity.genesis_hash != TESTNET_GENESIS)
    {
        return Err(SdkError::Manifest(
            "manifest belongs to a different Testnet generation; reviewed current installation required".into(),
        ));
    }
    Ok(Some(ChainIdentity::new(
        Some(identity.network_id.clone()),
        identity.shard_id.clone(),
        GenesisHash::parse_hex(&identity.genesis_hash)?,
    )?))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedComponent {
    pub uri: String,
    pub version: i64,
}

pub struct Client {
    inner: RcashClient,
    manifest: Manifest,
    shard: String,
    identity: Option<ChainIdentity>,
    phlo_limit: i64,
    phlo_price: i64,
    cache: Mutex<BTreeMap<ComponentKey, ResolvedComponent>>,
}

impl Client {
    pub const DEFAULT_PHLO_LIMIT: i64 = 4_000_000;
    pub const DEFAULT_PHLO_PRICE: i64 = 1;
    pub const DEFAULT_SHARD: &'static str = "/root";

    pub fn reader(node: &str, manifest: Manifest) -> Result<Self> {
        Self::build(node, manifest, None)
    }

    pub fn new(node: &str, manifest: Manifest, key: KeyPair) -> Result<Self> {
        Self::build(node, manifest, Some(key))
    }

    pub fn with_node(node: NodeClient, manifest: Manifest, key: Option<KeyPair>) -> Result<Self> {
        let identity = reviewed_identity(node.base_url(), &manifest)?;
        let shard = identity.as_ref().map_or_else(
            || Self::DEFAULT_SHARD.to_string(),
            |identity| identity.shard_id.clone(),
        );
        let mut inner = RcashClient::with_node(node, key)
            .with_shard(shard.clone())
            .with_phlo(Self::DEFAULT_PHLO_LIMIT, Self::DEFAULT_PHLO_PRICE);
        if let Some(identity) = &identity {
            inner.set_network_identity(identity.clone());
        }
        Ok(Self {
            inner,
            manifest,
            shard,
            identity,
            phlo_limit: Self::DEFAULT_PHLO_LIMIT,
            phlo_price: Self::DEFAULT_PHLO_PRICE,
            cache: Mutex::new(BTreeMap::new()),
        })
    }

    fn build(node: &str, manifest: Manifest, key: Option<KeyPair>) -> Result<Self> {
        let node_client = node_client(node, Self::DEFAULT_SHARD)?;
        Self::with_node(node_client, manifest, key)
    }

    pub fn set_network(&mut self, shard: &str, phlo_limit: i64, phlo_price: i64) -> Result<()> {
        if self
            .identity
            .as_ref()
            .is_some_and(|identity| identity.shard_id != shard)
        {
            return Err(SdkError::Manifest(
                "shard does not match reviewed manifest".into(),
            ));
        }
        self.inner
            .set_network(shard.to_string(), phlo_limit, phlo_price);
        self.shard = shard.to_string();
        self.phlo_limit = phlo_limit;
        self.phlo_price = phlo_price;
        self.cache_lock().clear();
        Ok(())
    }

    fn required_identity(&self) -> Result<&ChainIdentity> {
        let identity = self.identity.as_ref().ok_or_else(|| {
            SdkError::Manifest("writes require reviewed manifest chainIdentity".into())
        })?;
        if self.inner.signing_policy().identity() != Some(identity)
            || self.shard != identity.shard_id
        {
            return Err(SdkError::Manifest("signing identity changed".into()));
        }
        Ok(identity)
    }

    /// Fresh read-only preflight of the reviewed installation. Neither raw status
    /// nor a cached component URI can authorize a write.
    pub async fn verify_signing_identity(&self) -> Result<()> {
        let identity = self.required_identity()?;
        let status = self.node().seed_status().await?;
        if status["networkId"].as_str() != identity.network_id.as_deref()
            || status["shardId"].as_str() != Some(identity.shard_id.as_str())
        {
            return Err(SdkError::Manifest(
                "node status does not match reviewed chain".into(),
            ));
        }
        let topology = self.node().shards_on(self.node().base_url(), None).await?;
        let rows: Vec<_> = topology
            .shards
            .iter()
            .filter(|row| row.shard_id == identity.shard_id)
            .collect();
        if topology.primary_shard != identity.shard_id
            || rows.len() != 1
            || !rows[0].primary
            || rows[0].genesis_hash != Some(identity.genesis_hash)
        {
            return Err(SdkError::Manifest(
                "primary genesis does not match reviewed chain".into(),
            ));
        }
        let genesis = identity.genesis_hash.to_hex();
        let zero = self.node().block(&genesis).await?;
        let block = &zero["blockInfo"];
        if block["blockNumber"].as_i64() != Some(0)
            || block["blockHash"].as_str() != Some(genesis.as_str())
            || block["shardId"].as_str() != Some(identity.shard_id.as_str())
        {
            return Err(SdkError::Manifest(
                "height-zero block does not match reviewed genesis".into(),
            ));
        }
        Ok(())
    }

    pub async fn verify_installation(&self) -> Result<BTreeMap<ComponentKey, ResolvedComponent>> {
        self.verify_signing_identity().await?;
        let components = self.resolve_all().await?;
        for (key, resolved) in &components {
            if resolved.uri != self.manifest.component_uri(*key) {
                return Err(SdkError::Manifest(
                    "resolved components differ from reviewed installation".into(),
                ));
            }
        }
        Ok(components)
    }

    /// An explicit faucet operation, not a signed deploy. Refuse until the
    /// reviewed chain and installation are established.
    pub async fn faucet(&self, address: &str) -> Result<Value> {
        self.verify_installation().await?;
        Ok(self.node().faucet(address).await?)
    }

    fn cache_lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<ComponentKey, ResolvedComponent>> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn key(&self) -> Option<&KeyPair> {
        self.inner.key()
    }

    pub fn has_key(&self) -> bool {
        self.inner.key().is_some()
    }

    pub fn address(&self) -> Result<String> {
        Ok(self.inner.address()?)
    }

    pub fn shard(&self) -> &str {
        &self.shard
    }

    pub fn phlo(&self) -> (i64, i64) {
        (self.phlo_limit, self.phlo_price)
    }

    pub fn node(&self) -> &NodeClient {
        self.inner.node()
    }

    pub async fn height(&self) -> Result<i64> {
        Ok(self.inner.height().await?)
    }

    pub async fn status(&self) -> Result<Value> {
        Ok(self.inner.node().status().await?)
    }

    pub async fn deploy_status(&self, deploy_id: &str) -> Result<DeployStatus> {
        Ok(self.inner.node().deploy_status(deploy_id).await?)
    }

    /// Resolve a component through SureRoot. Results are cached for the client's life.
    pub async fn resolve(&self, key: ComponentKey) -> Result<ResolvedComponent> {
        if let Some(hit) = self.cache_lock().get(&key).cloned() {
            return Ok(hit);
        }
        let term = wire::resolve_term(self.manifest.root_uri(), key.as_str(), 1)?;
        let (value, _meta) = wire::explore_value(&self.inner, &term).await?;
        let values = wire::decode_reply(&value)?;
        let resolved = parse_resolved(&values)?;
        self.cache_lock().insert(key, resolved.clone());
        Ok(resolved)
    }

    pub async fn resolve_all(&self) -> Result<BTreeMap<ComponentKey, ResolvedComponent>> {
        let keys = ComponentKey::ALL;
        let term = wire::resolve_many_term(
            self.manifest.root_uri(),
            &keys
                .iter()
                .map(|key| key.as_str().to_string())
                .collect::<Vec<_>>(),
            1,
        )?;
        let (value, _meta) = wire::explore_value(&self.inner, &term).await?;
        let values = wire::decode_reply(&value)?;
        let map = values
            .first()
            .and_then(RhoValue::as_map)
            .ok_or_else(|| SdkError::decode("resolveMany", "reply", DecodeKind::WrongType))?;
        let mut resolved = BTreeMap::new();
        for key in keys.iter() {
            let entry = map.get(key.as_str()).ok_or_else(|| {
                SdkError::decode("resolveMany", key.as_str(), DecodeKind::Missing)
            })?;
            let entry = entry.as_map().ok_or_else(|| {
                SdkError::decode("resolveMany", key.as_str(), DecodeKind::WrongType)
            })?;
            let uri = entry
                .get("uri")
                .and_then(RhoValue::as_str)
                .ok_or_else(|| SdkError::decode("resolveMany", "uri", DecodeKind::WrongType))?;
            let version = entry
                .get("version")
                .and_then(RhoValue::as_int)
                .ok_or_else(|| SdkError::decode("resolveMany", "version", DecodeKind::WrongType))?;
            resolved.insert(
                *key,
                ResolvedComponent {
                    uri: uri.to_string(),
                    version,
                },
            );
        }
        for (key, component) in &resolved {
            self.cache_lock().insert(*key, component.clone());
        }
        Ok(resolved)
    }

    pub async fn read(&self, uri: &str, arm: &str, args: &[String]) -> Result<Read<Value>> {
        let term = wire::call_term(uri, arm, args)?;
        let (value, meta) = wire::explore_value(&self.inner, &term).await?;
        Ok(Read {
            value: value.to_json(),
            meta,
        })
    }

    pub async fn read_component(
        &self,
        key: ComponentKey,
        arm: &str,
        args: &[String],
    ) -> Result<Read<Value>> {
        let component = self.resolve(key).await?;
        self.read(&component.uri, arm, args).await
    }

    pub async fn write(&self, uri: &str, arm: &str, args: &[String]) -> Result<Write<Value>> {
        if !self.has_key() {
            return Err(SdkError::NoKey);
        }
        self.verify_installation().await?;
        self.write_checked(uri, arm, args).await
    }

    async fn write_checked(&self, uri: &str, arm: &str, args: &[String]) -> Result<Write<Value>> {
        let term = wire::call_term_signed(uri, arm, args)?;
        let receipt = wire::deploy_receipt(&self.inner, &term).await?;
        let value = wire::reply_json(&receipt)?;
        Ok(Write { value, receipt })
    }

    pub async fn write_component(
        &self,
        key: ComponentKey,
        arm: &str,
        args: &[String],
    ) -> Result<Write<Value>> {
        if !self.has_key() {
            return Err(SdkError::NoKey);
        }
        let components = self.verify_installation().await?;
        let component = components
            .get(&key)
            .ok_or_else(|| SdkError::Manifest("reviewed component not found".into()))?;
        self.write_checked(&component.uri, arm, args).await
    }

    pub async fn deploy_term(&self, term: &str) -> Result<Write<Value>> {
        if !self.has_key() {
            return Err(SdkError::NoKey);
        }
        self.verify_installation().await?;
        let receipt = wire::deploy_receipt(&self.inner, term).await?;
        let value = wire::reply_json(&receipt)?;
        Ok(Write { value, receipt })
    }
}

pub fn parse_resolved(values: &[RhoValue]) -> Result<ResolvedComponent> {
    let uri = values
        .first()
        .and_then(RhoValue::as_str)
        .ok_or_else(|| SdkError::decode("resolve", "uri", DecodeKind::WrongType))?;
    let version = values
        .get(1)
        .and_then(RhoValue::as_int)
        .ok_or_else(|| SdkError::decode("resolve", "version", DecodeKind::WrongType))?;
    Ok(ResolvedComponent {
        uri: uri.to_string(),
        version,
    })
}

fn node_client(node: &str, shard: &str) -> Result<NodeClient> {
    let options = PoolOptions {
        discovery: DiscoveryMode::Disabled,
        shard_id: shard.to_string(),
        ..PoolOptions::default()
    };
    Ok(NodeClient::new_with_options(node, options)?)
}


#[cfg(test)]
mod identity_tests {
    use super::*;

    fn manifest(identity: Option<Value>) -> Result<Manifest> {
        let mut entries: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for key in ComponentKey::ALL {
            let list = entries.entry(key.manifest_file().to_string()).or_default();
            list.resize(list.len().max(key.manifest_index() + 1), String::new());
            list[key.manifest_index()] = format!("rho:id:{}", key.as_str());
        }
        let mut value = serde_json::json!({
            "root_uri": "rho:id:fixture-root",
            "components": entries
        });
        if let Some(identity) = identity {
            value["chainIdentity"] = identity;
        }
        Ok(Manifest::from_json(&value.to_string())?)
    }

    #[test]
    fn obsolete_or_unbound_public_manifest_cannot_enable_writes() -> Result<()> {
        let historical = manifest(Some(serde_json::json!({
            "networkId": "testnet-133b1d307b175012",
            "shardId": "/testnet",
            "genesisHash": "133b1d307b1750129cf0cfb69c4c8f950da21c4e8db2a6a076464d0ccfd98d44"
        })))?;
        assert!(reviewed_identity(TESTNET_NODE, &historical).is_err());
        let no_binding = Client::reader(TESTNET_NODE, manifest(None)?)?;
        assert!(no_binding.required_identity().is_err());
        let current = manifest(Some(serde_json::json!({
            "networkId": TESTNET_NETWORK,
            "shardId": "/testnet",
            "genesisHash": TESTNET_GENESIS
        })))?;
        let mut client = Client::reader(TESTNET_NODE, current)?;
        let pinned = client.required_identity()?.clone();
        assert!(client.set_network("/root", 1, 1).is_err());
        assert_eq!(client.required_identity()?, &pinned);
        Ok(())
    }
}
