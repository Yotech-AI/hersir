// HT-111 QA: the contract of feature batches between the window and the app, read on both sides as text (Vite's ?raw), so a
// change on one side without the other fails here:
// - `listBatches`, `createBatch`, `addToBatch` and `removeFromBatch` in src/api.ts call the Tauri commands `list_batches`,
//   `create_batch`, `add_to_batch` and `remove_from_batch` with the argument names those commands take;
// - each command is registered with Tauri and is on ALLOWED (a read, or a write on its project or card), not on HOST_ONLY;
// - `Batch` and `BatchCard` in src/types.ts have the fields `gizai_core::batches` sends (camelCase), and a card says its batch
//   (`Task.batchId`, `tasks.rs`);
// - the chat names the three tools' calls (src/lib/chat.ts).
import { describe, expect, it, vi } from "vitest";
import libRs from "../src-tauri/src/lib.rs?raw";
import batchesRs from "../src-tauri/src/batches.rs?raw";
import coreBatchesRs from "../crates/gizai-core/src/batches.rs?raw";
import modelRs from "../crates/gizai-core/src/model.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import apiTs from "./api.ts?raw";
import typesTs from "./types.ts?raw";
import chatTs from "./lib/chat.ts?raw";

const invoked: [string, unknown][] = [];
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "list_batches" ? [] : null); },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");

const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
/** The Tauri command `name`'s signature in src-tauri/src/batches.rs. */
const command = (name: string) => {
  const at = batchesRs.indexOf(`pub async fn ${name}`);
  expect(at, name).toBeGreaterThan(-1);
  return batchesRs.slice(at, batchesRs.indexOf("{\n", at));
};
/** The fields of the Rust struct `name` in gizai_core::batches, camelCase as serde sends them. */
const rustFields = (name: string) => {
  const at = coreBatchesRs.indexOf(`pub struct ${name} {`);
  expect(at, name).toBeGreaterThan(-1);
  const body = coreBatchesRs.slice(at, coreBatchesRs.indexOf("\n}", at));
  return [...body.matchAll(/^\s+pub (\w+):/gm)].map((m) => m[1].replace(/_(\w)/g, (_, c: string) => c.toUpperCase()));
};
/** The fields of the TypeScript type `name` in src/types.ts. */
const tsFields = (name: string) => {
  const at = typesTs.indexOf(`export type ${name} = {`);
  expect(at, name).toBeGreaterThan(-1);
  const body = typesTs.slice(at + `export type ${name} = {`.length, typesTs.indexOf("\n};", at));
  return [...body.replace(/\/\*\*[\s\S]*?\*\//g, "").matchAll(/(\w+)\??:/g)].map((m) => m[1]);
};

describe("the batch commands in src/api.ts", () => {
  it("call their Tauri commands with the arguments the commands take", async () => {
    invoked.length = 0;
    expect(await api.listBatches()).toEqual([]);
    await api.listBatches("p-ht");
    await api.createBatch("p-ht", "Website redesign", ["HT-102", "HT-103", "HT-104"]);
    await api.addToBatch("b-1", "HT-105");
    await api.removeFromBatch("HT-103");
    expect(invoked).toEqual([
      ["list_batches", { projectId: null }],
      ["list_batches", { projectId: "p-ht" }],
      ["create_batch", { projectId: "p-ht", name: "Website redesign", cardIds: ["HT-102", "HT-103", "HT-104"] }],
      ["add_to_batch", { batchId: "b-1", cardId: "HT-105" }],
      ["remove_from_batch", { cardId: "HT-103" }],
    ]);
    expect(apiTs).toMatch(/export const listBatches = \(projectId: string \| null = null\) => invoke<T\.Batch\[\]>\("list_batches"/);
    expect(apiTs).toMatch(/export const createBatch = \(projectId: string, name: string, cardIds: string\[\]\) =>\s*invoke<T\.Batch>\("create_batch"/);
  });

  it("whose commands take those names (Tauri turns project_id into projectId)", () => {
    expect(command("list_batches")).toMatch(/project_id: Option<String>\) -> R<Vec<Batch>>/);
    expect(command("create_batch")).toMatch(/project_id: String, name: String, card_ids: Vec<String>\) -> R<Batch>/);
    expect(command("add_to_batch")).toMatch(/batch_id: String, card_id: String\) -> R<Batch>/);
    expect(command("remove_from_batch")).toMatch(/card_id: String\) -> R<\(\)>/);
  });

  it("are registered with Tauri and on ALLOWED, a read or a write on their project or card, and not on HOST_ONLY", () => {
    for (const name of ["list_batches", "create_batch", "add_to_batch", "remove_from_batch"]) {
      expect(handler, name).toMatch(new RegExp(`\\bbatches::${name}\\b`));
      expect(hostOnly, name).not.toMatch(new RegExp(`"${name}"`));
    }
    expect(allowed).toContain("read list_batches = batches::list_batches [st] (project_id: Option<String>);");
    expect(allowed).toContain("write create_batch = batches::create_batch [st] (project_id: String, name: String, card_ids: Vec<String>) @ Project(project_id);");
    expect(allowed).toContain("write add_to_batch = batches::add_to_batch [app st] (batch_id: String, card_id: String) @ Task(card_id);");
    expect(allowed).toContain("write remove_from_batch = batches::remove_from_batch [app st] (card_id: String) @ Task(card_id);");
  });
});

describe("the types", () => {
  it("Batch and BatchCard have the fields gizai_core::batches sends", () => {
    expect(coreBatchesRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\npub struct BatchCard/);
    expect(coreBatchesRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\npub struct Batch \{/);
    expect(tsFields("BatchCard").sort()).toEqual(rustFields("BatchCard").sort());
    expect(tsFields("Batch").sort()).toEqual(rustFields("Batch").sort());
  });

  it("a card says which batch it is in", () => {
    expect(modelRs).toMatch(/pub batch_id: Option<String>,/);
    expect(typesTs).toMatch(/batchId\?: string \| null;/);
  });
});

describe("the chat", () => {
  it("names the batch tools' calls", () => {
    expect(chatTs).toContain('create_batch: ["Made the batch", "make the batch"]');
    expect(chatTs).toContain('add_to_batch: ["Added to a batch", "add to a batch"]');
    expect(chatTs).toContain('remove_from_batch: ["Took out of its batch", "take out of its batch"]');
  });
});
