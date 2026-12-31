export interface NetworkProfile {
  name: "devnet" | "testnet" | "custom";
  node: string;
  shard: string;
  phloLimit: number;
  phloPrice: number;
  manifestPath: string;
  faucetUrl: string;
  expectedNetworkId?: string;
  genesis?: string;
}

export const DEVNET: NetworkProfile = {
  name: "devnet",
  node: "http://localhost:40403",
  shard: "/root",
  phloLimit: 8_000_000,
  phloPrice: 1,
  manifestPath: "devnet.json",
  faucetUrl: "http://localhost:40403/api/v1/faucet",
};

export const TESTNET: NetworkProfile = {
  name: "testnet",
  node: "https://testnet.rhobot.net",
  shard: "/testnet",
  phloLimit: 8_000_000,
  phloPrice: 1,
  manifestPath: "testnet.json",
  faucetUrl: "https://testnet.rhobot.net/api/faucet",
  expectedNetworkId: "testnet-b8ff68fc33437e42",
  genesis: "b8ff68fc33437e42528a340d8e69b13ccc4fc6be25b6bb8848362d7e77e38919",
};

// Historical installation identity, not a current Testnet deployment.
export const RETIRED_TESTNET_IDENTITY = {
  networkId: "testnet-133b1d307b175012",
  genesisHash: "133b1d307b1750129cf0cfb69c4c8f950da21c4e8db2a6a076464d0ccfd98d44",
};

function hostname(node: string): string {
  try {
    return new URL(node).hostname;
  } catch {
    return "";
  }
}

export function isTestnetNode(node: string): boolean {
  return hostname(node) === "testnet.rhobot.net";
}

export function networkForNode(node: string): NetworkProfile {
  if (isTestnetNode(node)) return { ...TESTNET, node };
  if (["localhost", "127.0.0.1", "[::1]"].includes(hostname(node))) {
    return { ...DEVNET, node };
  }
  return {
    name: "custom",
    node,
    shard: "/root",
    phloLimit: 8_000_000,
    phloPrice: 1,
    manifestPath: "devnet.json",
    faucetUrl: `${node.replace(/\/$/, "")}/api/v1/faucet`,
  };
}

/** A chain pin must be supplied by the reviewed installation manifest, never
 * created from a first observation or an old cached root. */
export function manifestIdentity(profile: NetworkProfile, document: string) {
  const parsed = JSON.parse(document) as { chainIdentity?: {
    networkId?: unknown; shardId?: unknown; genesisHash?: unknown;
  } };
  const identity = parsed.chainIdentity;
  if (!identity || typeof identity.networkId !== "string" || !identity.networkId
      || typeof identity.shardId !== "string" || identity.shardId !== profile.shard
      || typeof identity.genesisHash !== "string" || !/^[0-9a-f]{64}$/i.test(identity.genesisHash)) {
    throw new Error("A reviewed deployment manifest with full chainIdentity is required; writes disabled.");
  }
  if (profile.name === "testnet" &&
      (profile.node.replace(/\/+$/, "") !== TESTNET.node
        || identity.networkId !== TESTNET.expectedNetworkId
        || identity.genesisHash.toLowerCase() !== TESTNET.genesis)) {
    throw new Error("Current Testnet requires a reviewed manifest for its current genesis; historical roots are not writable.");
  }
  return {
    networkId: identity.networkId,
    shardId: identity.shardId,
    genesisHash: identity.genesisHash.toLowerCase(),
  };
}

export function manifestUrl(profile: NetworkProfile): string {
  const base = import.meta.env.BASE_URL || "/";
  const prefix = base.endsWith("/") ? base : `${base}/`;
  return `${prefix}${profile.manifestPath.replace(/^\//, "")}`;
}

export function isRhoUri(value: string): boolean {
  return /^rho:id:[A-Za-z0-9:_/-]+$/.test(value.trim());
}
