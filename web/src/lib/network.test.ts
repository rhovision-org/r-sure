import { describe, expect, it } from "vitest";
import { manifestIdentity, networkForNode, RETIRED_TESTNET_IDENTITY, TESTNET } from "./network";
import { parseWrite } from "./api";

describe("reviewed chain identity", () => {
  const profile = networkForNode(TESTNET.node);
  const current = {
    networkId: TESTNET.expectedNetworkId,
    shardId: TESTNET.shard,
    genesisHash: TESTNET.genesis,
  };
  it("refuses unbound and old Testnet installation manifests", () => {
    expect(() => manifestIdentity(profile, JSON.stringify({ root_uri: "rho:id:old" }))).toThrow();
    expect(() => manifestIdentity(profile, JSON.stringify({
      chainIdentity: { ...RETIRED_TESTNET_IDENTITY, shardId: "/testnet" },
    }))).toThrow();
    expect(manifestIdentity(profile, JSON.stringify({chainIdentity:current}))).toEqual(current);
  });
  it("does not classify a hostname substring as the reviewed public endpoint", () => {
    expect(networkForNode("https://testnet.rhobot.net.example.invalid").name).toBe("custom");
    expect(() => manifestIdentity(networkForNode("http://testnet.rhobot.net"), JSON.stringify({
      chainIdentity:current,
    }))).toThrow();
  });
  it("does not accept a finalized boolean without an inclusion identity", () => {
    expect(() => parseWrite(JSON.stringify({ok:true,data:[],deploy:{finalized:true}}))).toThrow();
    const receipt = {
      finalized:true, blockHash:"ab".repeat(32), blockNumber:2,
      genesisHash:current.genesisHash, shardId:current.shardId,
      deployId:"fixture", termBytes:3, status:"processed",
    };
    expect(parseWrite(JSON.stringify({ok:true,data:[],deploy:receipt})).deploy).toEqual(receipt);
  });
});
