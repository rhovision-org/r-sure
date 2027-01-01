import { create } from "zustand";
import { initWasm, Rsure } from "../wasm";
import * as db from "./db";
import {
  DEVNET,
  manifestUrl,
  manifestIdentity,
  networkForNode,
  type NetworkProfile,
} from "./network";
import type { StoredKeystore } from "./types";

const NODE_KEY = "rsure.node";
const manifestKey = (node: string) => `rsure.manifest.${node}`;

export type WalletStatus = "idle" | "loading" | "locked" | "unlocked" | "error";

export interface Readiness {
  state: "idle" | "checking" | "ready" | "error";
  networkId?: string;
  shard?: string;
  root?: string;
  components?: Record<string, { uri: string; version: number }>;
  error?: string;
}

interface WalletState {
  status: WalletStatus;
  address: string | null;
  publicKey: string | null;
  client: Rsure | null;
  node: string;
  profile: NetworkProfile;
  manifest: string | null;
  readiness: Readiness;
  profiles: StoredKeystore[];
  error: string | null;
  unlockOpen: boolean;

  boot: () => Promise<void>;
  setNode: (node: string) => Promise<void>;
  setManifest: (document: string) => Promise<void>;
  refreshReadiness: () => Promise<void>;
  refreshProfiles: () => Promise<void>;
  openUnlock: () => void;
  closeUnlock: () => void;
  createWallet: (password: string, label?: string) => Promise<string>;
  unlock: (document: string, password: string) => Promise<string>;
  unlockSaved: (address: string, password: string) => Promise<void>;
  switchProfile: (address: string, password: string) => Promise<void>;
  lock: () => void;
  exportKeystore: (password: string) => Promise<string>;
  clientOrThrow: () => Rsure;
  writesReady: () => boolean;
}

function initialNode(): string {
  return localStorage.getItem(NODE_KEY) || DEVNET.node;
}

function text(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function retry<T>(work: () => Promise<T>, attempts = 4): Promise<T> {
  let last: unknown;
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    try {
      return await work();
    } catch (error) {
      last = error;
      if (attempt + 1 < attempts) {
        await new Promise((resolve) => window.setTimeout(resolve, 1_200 * 2 ** attempt));
      }
    }
  }
  throw last;
}

async function manifestFor(profile: NetworkProfile, node: string): Promise<string> {
  // A deployed manifest wins over a cached one: a reinstall changes the Root, and an old
  // Root resolves to nothing. The cache is only a fallback when the fetch is unavailable.
  const url = manifestUrl(profile);
  try {
    const response = await fetch(url, { cache: "no-store" });
    if (response.ok) {
      const document = await response.text();
      localStorage.setItem(manifestKey(node), document);
      return document;
    }
  } catch {
    // offline or a static host without the file
  }
  const stored = localStorage.getItem(manifestKey(node));
  if (stored) return stored;
  throw new Error(
    `no manifest at ${url} and none saved. Install the contracts, then paste deployments/${profile.manifestPath} in Settings.`,
  );
}

export const useWallet = create<WalletState>((set, get) => ({
  status: "idle",
  address: null,
  publicKey: null,
  client: null,
  node: initialNode(),
  profile: networkForNode(initialNode()),
  manifest: null,
  readiness: { state: "idle" },
  profiles: [],
  error: null,
  unlockOpen: true,

  boot: async () => {
    if (get().status === "loading") return;
    set({ status: "loading", error: null, readiness: { state: "checking" } });
    try {
      await initWasm();
      const node = get().node;
      const profile = networkForNode(node);
      const manifest = await manifestFor(profile, node);
      const client = new Rsure(node, manifest);
      client.set_network(
        profile.shard,
        BigInt(profile.phloLimit),
        BigInt(profile.phloPrice),
      );
      const profiles = await db.listKeystores();
      set({
        client,
        profile,
        manifest,
        profiles,
        status: "locked",
      });
      await get().refreshReadiness();
    } catch (error) {
      set({
        status: "error",
        error: text(error),
        readiness: { state: "error", error: text(error) },
      });
    }
  },

  setNode: async (node: string) => {
    localStorage.setItem(NODE_KEY, node);
    const current = get();
    try {
      current.client?.lock();
    } catch {
      // A reader with no key is already locked.
    }
    set({
      node,
      profile: networkForNode(node),
      client: null,
      manifest: null,
      address: null,
      publicKey: null,
      status: "idle",
      error: null,
      readiness: { state: "idle" },
    });
    await get().boot();
  },

  setManifest: async (document: string) => {
    const node = get().node;
    const profile = networkForNode(node);
    const client = new Rsure(node, document);
    client.set_network(
      profile.shard,
      BigInt(profile.phloLimit),
      BigInt(profile.phloPrice),
    );
    localStorage.setItem(manifestKey(node), document);
    set({ client, manifest: document, profile, status: "locked", error: null });
    await get().refreshReadiness();
  },

  refreshReadiness: async () => {
    const client = get().client;
    if (!client) return;
    set({ readiness: { ...get().readiness, state: "checking", error: undefined } });
    try {
      const document = get().manifest;
      if (!document) throw new Error("Reviewed installation manifest missing.");
      const profile = get().profile;
      const identity = manifestIdentity(profile, document);
      const status = JSON.parse(await retry(() => client.status())) as {
        networkId?: string;
        shardId?: string;
      };
      if (status.networkId !== identity.networkId || status.shardId !== identity.shardId) {
        throw new Error("Node network or shard does not match the reviewed installation.");
      }
      // WASM independently checks primary topology, block zero and all reviewed
      // Root component URIs. UI status alone is not signing authorization.
      await client.verify_installation();
      const resolved = JSON.parse(await retry(() => client.resolve_all())) as {
        ok: boolean;
        components?: Record<string, { uri: string; version: number }>;
        message?: string;
      };
      if (!resolved.ok || !resolved.components) {
        throw new Error(resolved.message ?? "component resolution failed");
      }
      const components = resolved.components;
      if (get().client !== client || get().manifest !== document) return;
      set({
        readiness: {
          state: "ready",
          networkId: status.networkId,
          shard: status.shardId,
          root: get().manifest ? JSON.parse(get().manifest!).root_uri : undefined,
          components,
        },
      });
    } catch (error) {
      if (get().client !== client) return;
      set({
        readiness: { state: "error", error: text(error) },
      });
    }
  },

  refreshProfiles: async () => {
    set({ profiles: await db.listKeystores() });
  },

  openUnlock: () => set({ unlockOpen: true }),
  closeUnlock: () => set({ unlockOpen: false }),

  createWallet: async (password: string, label = "wallet") => {
    const { node, manifest, profile } = get();
    if (!manifest) throw new Error("the wallet has not booted");
    const client = new Rsure(node, manifest);
    client.set_network(profile.shard, BigInt(profile.phloLimit), BigInt(profile.phloPrice));
    const document = client.create_wallet(password);
    const address = client.address();
    if (!address) throw new Error("the new wallet has no address");
    await db.saveKeystore(address, document, label);
    set({
      client,
      status: "unlocked",
      address,
      publicKey: client.public_key() ?? null,
      profiles: await db.listKeystores(),
      error: null,
      unlockOpen: false,
    });
    return document;
  },

  unlock: async (document: string, password: string) => {
    const { node, manifest, profile } = get();
    if (!manifest) throw new Error("the wallet has not booted");
    const client = new Rsure(node, manifest);
    client.set_network(profile.shard, BigInt(profile.phloLimit), BigInt(profile.phloPrice));
    const address = client.unlock(document, password);
    await db.saveKeystore(address, document);
    set({
      client,
      status: "unlocked",
      address,
      publicKey: client.public_key() ?? null,
      profiles: await db.listKeystores(),
      error: null,
      unlockOpen: false,
    });
    return address;
  },

  unlockSaved: async (address: string, password: string) => {
    const stored = await db.loadKeystore(address);
    if (!stored) throw new Error(`no saved keystore for ${address}`);
    await get().unlock(stored.document, password);
  },

  switchProfile: async (address: string, password: string) => {
    get().lock();
    await get().unlockSaved(address, password);
  },

  lock: () => {
    const { node, manifest, profile } = get();
    let client = get().client;
    if (manifest) {
      client = new Rsure(node, manifest);
      client.set_network(profile.shard, BigInt(profile.phloLimit), BigInt(profile.phloPrice));
    }
    set({ client, status: "locked", address: null, publicKey: null, unlockOpen: true });
  },

  exportKeystore: async (password: string) => {
    const client = get().clientOrThrow();
    return client.export_keystore(password);
  },

  clientOrThrow: () => {
    const client = get().client;
    if (!client) throw new Error("the wallet has not booted");
    return client;
  },

  writesReady: () => get().readiness.state === "ready" && get().status === "unlocked",
}));
