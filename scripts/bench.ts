#!/usr/bin/env bun
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as net from "node:net";
import * as os from "node:os";
import * as path from "node:path";

const OVERLAY_IDS = ["model.muse-ember", "nudge.model.muse-ember"];
const MODEL = "opencode-go/muse-ember-1.1";
const TOKEN_CAP = 10_000_000;
const PRICE_STOP_USD = 5;

interface Price { inputPerM: number; outputPerM: number; cacheReadPerM: number; cacheWritePerM: number }
interface ArmDef { settings: Record<string, unknown>; prompts: Record<string, string> }
interface TaskDef { name: string; dir: string; commit?: string; fixture?: string; prompt: string; setup?: string; minutes: number; long?: boolean }
interface Row { experiment: string; arm: string; task: string; repeat: number; success: boolean; endReason: string; wallMs: number; modelMs: number; calls: number; fresh: number; cached: number; cacheCreation: number; output: number; cost: number | null; promptHashes: Record<string, string>; nudgeSeen: boolean; sha256: { binary: string; settings: string; tasks: string } }
interface RunOpts { benchRoot: string; bin: string; liveData: string; liveConfig: string; repoRoot: string; idleMs: number; sandbox: boolean; stubEnv?: Record<string, string>; only?: string }
interface Experiment { name: string; tasksRoot: string; arms: Record<string, ArmDef>; armNames: string[]; repeats: number }

function defaultArms(): Record<string, ArmDef> {
  return {
    A1: { settings: {}, prompts: {} },
    A2: { settings: {}, prompts: {} },
    B: { settings: {}, prompts: { "model.muse-ember": "# No model notes\n", "nudge.model.muse-ember": "# No model notes\n" } },
  };
}

function sha256(data: string | Buffer): string {
  return createHash("sha256").update(data).digest("hex");
}

async function selftest(): Promise<void> {
  let pass = 0;
  const ok = (cond: boolean, label: string) => { if (!cond) throw new Error("selftest: " + label); pass++; console.log("ok", label); };
  const approx = (a: number, b: number) => Math.abs(a - b) < 1e-9;
  const mkRows = (arm: string, specs: [number, number, number][]): Row[] => {
    const rows: Row[] = [];
    specs.forEach(([succ, cost, wall], i) => {
      for (let t = 0; t < 8; t++) {
        rows.push({ experiment: "t", arm, task: "x" + t, repeat: i + 1, success: t < succ, endReason: "idle", wallMs: t === 0 ? wall : 0, modelMs: 0, calls: 0, fresh: 0, cached: 0, cacheCreation: 0, output: 0, cost: t === 0 ? cost : 0, promptHashes: {}, nudgeSeen: false, sha256: { binary: "", settings: "", tasks: "" } });
      }
    });
    return rows;
  };
  const base = [...mkRows("A1", [[8, 80, 800], [8, 88, 880], [8, 96, 960]]), ...mkRows("A2", [[8, 84, 840], [8, 92, 920], [8, 90, 900]])];
  ok(decide([...base, ...mkRows("B", [[8, 50, 795], [7, 49, 850], [8, 40, 700]])]) === "win", "decide win");
  ok(decide([...base, ...mkRows("B", [[6, 50, 795], [6, 49, 850], [6, 40, 700]])]) === "loss", "decide loss failed guard");
  ok(decide([...base, ...mkRows("B", [[8, 200, 900], [8, 200, 900], [8, 200, 900]])]) === "loss", "decide loss worse cost");
  ok(decide([...base, ...mkRows("B", [[8, 85, 850], [8, 85, 850], [8, 85, 850]])]) === "no difference shown", "decide no difference");
  const baseLow = [...mkRows("A1", [[6, 90, 800], [6, 90, 800], [6, 90, 800]]), ...mkRows("A2", [[6, 99, 880], [6, 99, 880], [6, 99, 880]])];
  ok(decide([...baseLow, ...mkRows("B", [[8, 40, 700], [0, 5, 50], [8, 48, 720]])]) === "no difference shown", "decide no-success repeat is highest");
  ok(JSON.stringify(armOrder(["A1", "A2", "B"], 1, 0)) === JSON.stringify(["A1", "A2", "B"]), "rotation repeat1 task0 identity");
  ok(JSON.stringify(armOrder(["A1", "A2", "B"], 1, 1)) === JSON.stringify(["A2", "B", "A1"]), "rotation repeat1 task1");
  ok(JSON.stringify(armOrder(["A1", "A2", "B"], 2, 0)) === JSON.stringify(["A2", "B", "A1"]), "rotation repeat2 task0");
  ok(hashGuardOK({ p: "1", "model.muse-ember": "x" }, { p: "1", "model.muse-ember": "y" }), "hash guard overlay differs ok");
  ok(!hashGuardOK({ p: "1" }, { p: "2" }), "hash guard policy differs refused");
  ok(hashGuardOK({ p: "1" }, { p: "1" }), "hash guard identical ok");
  ok(approx(costOf({ fresh: 100, cached: 40, cacheCreation: 10, output: 25 }, { inputPerM: 1, outputPerM: 2, cacheReadPerM: 0.1, cacheWritePerM: 0 }), 0.000154), "costOf priced");
  ok(costOf({ fresh: 1, cached: 0, cacheCreation: 0, output: 0 }, null) === null, "costOf unpriced null");
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "wick-bench-selftest-"));
  try {
    const tasksRoot = path.join(tmp, "tasks");
    const fxDir = path.join(tasksRoot, "fx");
    fs.mkdirSync(path.join(fxDir, "fx"), { recursive: true });
    fs.writeFileSync(path.join(fxDir, "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(fxDir, "task.json"), JSON.stringify({ fixture: "fx", prompt: "fix it", setup: "true", minutes: 1 }));
    fs.writeFileSync(path.join(fxDir, "check.sh"), "#!/bin/sh\ngrep -qx fixed file.txt\n");
    fs.writeFileSync(path.join(fxDir, "reference.patch"), "diff --git a/file.txt b/file.txt\n--- a/file.txt\n+++ b/file.txt\n@@ -1 +1 @@\n-base\n+fixed\n");
    const v = verifyTasks(tasksRoot);
    ok(v.length === 1 && v[0].untouchedFail && v[0].referencePass, "verify fixture untouched fails, reference passes");
    const liveData = path.join(tmp, "live-data");
    fs.mkdirSync(path.join(liveData, "models"), { recursive: true });
    fs.writeFileSync(path.join(liveData, "settings.json"), JSON.stringify({ default_model: "stub/model" }));
    fs.writeFileSync(path.join(liveData, "models", "catalogue.json"), JSON.stringify([{ id: MODEL, provider: "stub", label: "Stub", kind: "model", efforts: [], image_input: false, context_window: 1000, source: "test", stale: false, updated_at: 0, cost: { inputPerM: 1, outputPerM: 2, cacheReadPerM: 0.1, cacheWritePerM: 0 } }]));
    const liveConfig = path.join(tmp, "live-config");
    fs.mkdirSync(liveConfig, { recursive: true });
    fs.writeFileSync(path.join(liveConfig, "keys.json"), "{\"k\":\"BENCH-SECRET-MARKER\"}\n");
    const stub = path.join(tmp, "wick-stub");
    fs.writeFileSync(stub, stubSource());
    fs.chmodSync(stub, 0o755);
    const opts: RunOpts = { benchRoot: path.join(tmp, "bench"), bin: stub, liveData, liveConfig, repoRoot: tmp, idleMs: 300, sandbox: false };
    const exp: Experiment = { name: "selftest-exp", tasksRoot, arms: defaultArms(), armNames: ["A1", "B"], repeats: 1 };
    const rows = await runExperiment(exp, opts);
    ok(rows.length === 2, "stub run wrote 2 rows");
    const a1 = rows.find((r) => r.arm === "A1");
    const bRow = rows.find((r) => r.arm === "B");
    ok(!!a1 && !!bRow && a1.success && bRow.success && a1.endReason === "idle" && bRow.endReason === "idle", "stub rows success idle");
    ok(!!a1 && a1.modelMs === 1234 && a1.calls === 1 && a1.fresh === 100 && a1.cached === 40 && a1.output === 25, "stub row token and model-time sums");
    ok(!!a1 && a1.cost !== null && approx(a1.cost, 0.000154), "stub row cost from catalogue snapshot");
    ok(!!a1 && !!bRow && hashGuardOK(a1.promptHashes, bRow.promptHashes) && a1.promptHashes["model.muse-ember"] !== bRow.promptHashes["model.muse-ember"], "A and B differ only in overlay hashes");
    ok(!!a1 && a1.sha256.binary.length === 64 && a1.sha256.settings.length === 64 && a1.sha256.tasks.length === 64, "row sha256 fields present");
    const logPath = path.join(opts.benchRoot, "runs", "selftest-exp");
    const countPromptsIn = (dir: string) => fs.existsSync(dir) ? fs.readdirSync(dir).reduce((n, d) => n + (fs.existsSync(path.join(dir, d, "stub-prompts.log")) ? fs.readFileSync(path.join(dir, d, "stub-prompts.log"), "utf8").trim().split("\n").filter(Boolean).length : 0), 0) : 0;
    const countPrompts = () => countPromptsIn(logPath);
    const before = countPrompts();
    const wroteText = fs.readFileSync(path.join(opts.benchRoot, "runs", "selftest-exp", "results.jsonl"), "utf8");
    ok(!wroteText.includes("BENCH-SECRET-MARKER"), "no key material in results.jsonl");
    ok(!fs.readdirSync(logPath).some((d) => fs.existsSync(path.join(logPath, d, "config"))), "config gone after normal run");
    const rows2 = await runExperiment(exp, opts);
    ok(rows2.length === 2 && countPrompts() === before, "resume skips existing rows");
    ok(!fs.existsSync(path.join(logPath, "fx-A1-r1", "work")), "stale work cleaned at experiment start");
    const crashRoot = path.join(tmp, "crash-tasks");
    const boomDir = path.join(crashRoot, "boom", "fx");
    fs.mkdirSync(boomDir, { recursive: true });
    fs.writeFileSync(path.join(boomDir, "file.txt"), "base\n");
    fs.writeFileSync(path.join(crashRoot, "boom", "task.json"), JSON.stringify({ fixture: "fx", prompt: "x", setup: "false", minutes: 1 }));
    fs.writeFileSync(path.join(crashRoot, "boom", "check.sh"), "true\n");
    let crashThrew = false;
    try { await runExperiment({ name: "crash-exp", tasksRoot: crashRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, opts); } catch { crashThrew = true; }
    ok(crashThrew && !fs.existsSync(path.join(opts.benchRoot, "runs", "crash-exp", "boom-A1-r1", "config")), "config gone after crashed run");
    const priceBench = path.join(tmp, "bench-price");
    const seededDir = path.join(priceBench, "runs", "other-exp");
    fs.mkdirSync(seededDir, { recursive: true });
    fs.writeFileSync(path.join(seededDir, "results.jsonl"), JSON.stringify({ experiment: "other-exp", arm: "A1", task: "fx", repeat: 1, success: false, endReason: "limit", wallMs: 1, modelMs: 0, calls: 1, fresh: 0, cached: 0, cacheCreation: 0, output: 0, cost: 5.01, promptHashes: {}, nudgeSeen: false, sha256: { binary: "", settings: "", tasks: "" } }) + "\n");
    let pricedOut = false;
    try { await runExperiment({ name: "price-exp", tasksRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, benchRoot: priceBench }); } catch (e) { pricedOut = /priced stop/.test(String(e)); }
    const priceDir = path.join(priceBench, "runs", "price-exp");
    const pricePrompts = countPromptsIn(priceDir);
    ok(pricedOut && pricePrompts === 0, "$5 stop fires before any run, counting failed rows from other experiments");
    const midBench = path.join(tmp, "bench-mid");
    const midDir = path.join(midBench, "runs", "mid-exp");
    fs.mkdirSync(midDir, { recursive: true });
    fs.writeFileSync(path.join(midDir, "results.jsonl"), JSON.stringify({ experiment: "mid-exp", arm: "A1", task: "seeded", repeat: 1, success: false, endReason: "limit", wallMs: 1, modelMs: 0, calls: 1, fresh: 0, cached: 0, cacheCreation: 0, output: 0, cost: 4.9999, promptHashes: {}, nudgeSeen: false, sha256: { binary: "", settings: "", tasks: "" } }) + "\n");
    let midOut = false;
    try { await runExperiment({ name: "mid-exp", tasksRoot, arms: defaultArms(), armNames: ["A1", "B"], repeats: 1 }, { ...opts, benchRoot: midBench }); } catch (e) { midOut = /priced stop/.test(String(e)); }
    ok(midOut && countPromptsIn(path.join(midBench, "runs", "mid-exp")) === 1, "$5 stop fires between rows mid-experiment");
    const hangRoot = path.join(tmp, "hang-tasks");
    fs.mkdirSync(path.join(hangRoot, "hang", "fx"), { recursive: true });
    fs.writeFileSync(path.join(hangRoot, "hang", "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(hangRoot, "hang", "task.json"), JSON.stringify({ fixture: "fx", prompt: "x", minutes: 0.02 }));
    fs.writeFileSync(path.join(hangRoot, "hang", "check.sh"), "true\n");
    const hangRows = await runExperiment({ name: "hang-exp", tasksRoot: hangRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_HANG: "1" } });
    ok(hangRows.length === 1 && hangRows[0].endReason === "limit" && !hangRows[0].success, "minutes limit cancels hung run");
    ok(!fs.existsSync(path.join(opts.benchRoot, "runs", "hang-exp", "hang-A1-r1", "config")), "config gone after cancelled run");
    let dieThrew = false;
    try { await runExperiment({ name: "die-exp", tasksRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_DIE: "1" } }); } catch (e) { dieThrew = /error twice/.test(String(e)); }
    const dieRows = loadRows(path.join(opts.benchRoot, "runs", "die-exp"));
    ok(dieThrew && dieRows.length === 2 && dieRows.every((r) => r.endReason === "error"), "error twice stops experiment, both spends persisted");
    ok(!fs.existsSync(path.join(opts.benchRoot, "runs", "die-exp", "fx-A1-r1", "config")), "config gone after error twice");
    const retryRows = await runExperiment({ name: "retry-exp", tasksRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_DIE_ONCE: "1" } });
    ok(retryRows.length === 2 && retryRows[0].endReason === "error" && retryRows[1].success, "error row persisted, retry success completes cell");
    const retry2Rows = await runExperiment({ name: "retry-exp2", tasksRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_DIE_AFTER_USAGE_ONCE: "1" } });
    ok(retry2Rows.length === 2 && retry2Rows[0].endReason === "error" && retry2Rows[1].success && retry2Rows[1].calls === 1 && retry2Rows[1].fresh === 100, "retry starts fresh data: attempt-1 usage not double-counted");
    ok(!fs.existsSync(path.join(opts.benchRoot, "runs", "retry-exp", "fx-A1-r1", "config")), "config gone after retry success");
    let refused = false;
    try {
      const exp2: Experiment = { name: "vary-exp", tasksRoot, arms: defaultArms(), armNames: ["A1", "B"], repeats: 1 };
      await runExperiment(exp2, { ...opts, stubEnv: { WICK_BENCH_STUB_VARY: "1" } });
    } catch (e) { refused = /prompt hashes/.test(String(e)); }
    ok(refused, "prompt-hash guard stops experiment when policy differs");
    ok(stopAfterRepeat1([...mkRows("A1", [[8, 1, 1]]), ...mkRows("A2", [[5, 1, 1]])], ["A1", "A2"]) !== null, "stop point arm passes all");
    ok(stopAfterRepeat1([...mkRows("A1", [[4, 1, 1]]), ...mkRows("A2", [[5, 1, 1]])], ["A1", "A2"]) === null, "stop point mixed pass continues");
    ok(stopAfterRepeat1([...mkRows("A1", [[0, 1, 1]]), ...mkRows("A2", [[0, 1, 1]])], ["A1", "A2"]) !== null, "stop point all fail stops");
    const longRows = (nudge: boolean): Row[] => mkRows("A1", [[5, 1, 1]]).map((r, i) => i === 0 ? { ...r, task: "long1", nudgeSeen: nudge } : r);
    ok(stopAfterRepeat1(longRows(false), ["A1"], ["long1"]) !== null, "stop long task no nudge");
    ok(stopAfterRepeat1(longRows(true), ["A1"], ["long1"]) === null, "stop long task nudged continues");
    const selfPath = path.resolve(process.argv[1]);
    const cliBench = path.join(tmp, "bench-cli");
    const hbDir = path.join(cliBench, "held-back", "hb-a");
    fs.mkdirSync(path.join(hbDir, "fx"), { recursive: true });
    fs.writeFileSync(path.join(hbDir, "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(hbDir, "task.json"), JSON.stringify({ fixture: "fx", prompt: "change base to done", minutes: 1 }));
    fs.writeFileSync(path.join(hbDir, "check.sh"), "grep -qx done fx/file.txt\n");
    const cliExpFile = path.join(tmp, "cli-exp.json");
    fs.writeFileSync(cliExpFile, JSON.stringify({ name: "cli-exp", tasksRoot, armNames: ["A1", "B"], repeats: 1 }));
    const cliEnv = { ...process.env, WICK_BENCH_ROOT: cliBench, WICK_BENCH_BIN: stub, WICK_BENCH_LIVE_DATA: liveData, WICK_BENCH_LIVE_CONFIG: liveConfig, WICK_BENCH_IDLE_MS: "300", WICK_BENCH_NO_SANDBOX: "1" };
    const cliRun = spawnSync("bun", ["run", selfPath, "run", cliExpFile, "--held-back", "--only", "hb-a"], { encoding: "utf8", timeout: 120_000, env: cliEnv });
    const cliRows = fs.existsSync(path.join(cliBench, "runs", "cli-exp", "results.jsonl")) ? fs.readFileSync(path.join(cliBench, "runs", "cli-exp", "results.jsonl"), "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)) : [];
    ok(cliRun.status === 0 && cliRows.length === 2 && cliRows.every((r) => r.task === "hb-a"), "cli run <experiment.json> --held-back --only hb-a");
    const cliReport = spawnSync("bun", ["run", selfPath, "report", path.join(cliBench, "runs", "cli-exp", "results.jsonl")], { encoding: "utf8", timeout: 60_000, env: cliEnv });
    ok(cliReport.status === 0 && (cliReport.stdout ?? "").includes("verdict:"), "cli report <results.jsonl> positional");
    const sigRoot = path.join(tmp, "sig-tasks");
    fs.mkdirSync(path.join(sigRoot, "sig", "fx"), { recursive: true });
    fs.writeFileSync(path.join(sigRoot, "sig", "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(sigRoot, "sig", "task.json"), JSON.stringify({ fixture: "fx", prompt: "x", minutes: 5 }));
    fs.writeFileSync(path.join(sigRoot, "sig", "check.sh"), "true\n");
    const sigBench = path.join(tmp, "bench-sig");
    const sigExpFile = path.join(tmp, "sig-exp.json");
    fs.writeFileSync(sigExpFile, JSON.stringify({ name: "sig-exp", tasksRoot: sigRoot, armNames: ["A1"], repeats: 1 }));
    const sigEnv = { ...process.env, WICK_BENCH_ROOT: sigBench, WICK_BENCH_BIN: stub, WICK_BENCH_LIVE_DATA: liveData, WICK_BENCH_LIVE_CONFIG: liveConfig, WICK_BENCH_IDLE_MS: "300", WICK_BENCH_NO_SANDBOX: "1", WICK_BENCH_STUB_HANG: "1" };
    const sigChild = spawn("bun", ["run", selfPath, "run", sigExpFile], { env: sigEnv, stdio: "ignore" });
    const sigCfg = path.join(sigBench, "runs", "sig-exp", "sig-A1-r1", "config", "keys.json");
    let sigReady = false;
    for (let i = 0; i < 200 && !sigReady; i++) { sigReady = fs.existsSync(sigCfg); if (!sigReady) await sleep(100); }
    await sleep(300);
    sigChild.kill("SIGINT");
    const sigCode = await new Promise<number>((res) => { const t = setTimeout(() => res(-1), 15_000); sigChild.on("exit", (c) => { clearTimeout(t); res(c ?? -1); }); });
    const sigPidFile = path.join(sigBench, "runs", "sig-exp", "sig-A1-r1", "stub.pid");
    let stubDead = false;
    for (let i = 0; i < 20 && !stubDead && fs.existsSync(sigPidFile); i++) { try { process.kill(Number(fs.readFileSync(sigPidFile, "utf8")), 0); await sleep(100); } catch { stubDead = true; } }
    ok(sigReady && sigCode === 130 && stubDead && !fs.existsSync(path.join(sigBench, "runs", "sig-exp", "sig-A1-r1", "config")), "SIGINT kills daemon child and removes config");
    const probed = await bwrapProbe(tmp, liveData);
    if (probed === "fail") throw new Error("selftest: bwrap probe failed");
    console.log(probed === "pass" ? "ok bwrap probe: checkout, tasks and old sessions hidden, env cleared, skill readable, skills read-only" : "ok bwrap probe skipped (bwrap absent)");
    pass++;
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
  console.log("bench selftest:", pass, "passed");
}

function stubSource(): string {
  return [
    "#!/usr/bin/env bun",
    "import * as fs from \"node:fs\";",
    "import * as path from \"node:path\";",
    "const arg = (k) => { const i = process.argv.indexOf(k); return i >= 0 ? process.argv[i + 1] : \"\"; };",
    "const dataRoot = arg(\"--data-root\"), configRoot = arg(\"--config-root\"), port = Number(arg(\"--port\")) || 0;",
    "try { fs.writeFileSync(path.join(path.dirname(dataRoot), \"stub.pid\"), String(process.pid)); } catch { }",
    "if (process.env.WICK_BENCH_STUB_DIE === \"1\") process.exit(3);",
    "if (process.env.WICK_BENCH_STUB_DIE_ONCE === \"1\") { const cf = path.join(path.dirname(dataRoot), \"stub-count\"); if (!fs.existsSync(cf)) { fs.writeFileSync(cf, \"1\"); process.exit(3); } }",
    "const sessions = new Map(), projects = new Map();",
    "let seq = 0;",
    "function hashes() { const h = { policy: \"h-policy\", system: \"h-system\" }; for (const id of [\"model.muse-ember\", \"nudge.model.muse-ember\"]) { const f = path.join(configRoot, \"prompts\", id + \".md\"); const text = fs.existsSync(f) ? fs.readFileSync(f, \"utf8\") : \"\"; h[id] = text.trim() ? \"ov:\" + text.trim() : \"default:\" + id; if (process.env.WICK_BENCH_STUB_VARY === \"1\" && text.trim()) h.policy = \"h-policy-b\"; } return h; }",
    "Bun.serve({ port: port || 0, hostname: \"127.0.0.1\", async fetch(req) {",
    "  const url = new URL(req.url);",
    "  if (req.method === \"GET\" && url.pathname === \"/api/projects\") return Response.json([]);",
    "  if (req.method === \"POST\" && url.pathname === \"/api/projects\") { const body = await req.json(); const id = \"prj_\" + ++seq; projects.set(id, body); return Response.json({ id, name: body.name, root: body.root }, { status: 201 }); }",
    "  if (req.method === \"POST\" && url.pathname === \"/api/sessions\") { const body = await req.json(); const id = \"ses_\" + ++seq; sessions.set(id, { projectId: body.projectId, model: body.model || \"stub/model\" }); return Response.json({ id, title: body.title || \"\", model: body.model || \"stub/model\" }, { status: 201 }); }",
    "  const m = url.pathname.match(/^\\/api\\/sessions\\/([^/]+)\\/prompt$/);",
    "  if (req.method === \"POST\" && url.pathname.includes(\"/api/sessions/\") && url.pathname.endsWith(\"/prompt\") && process.env.WICK_BENCH_STUB_DIE_AFTER_USAGE_ONCE === \"1\") { const uf = path.join(path.dirname(dataRoot), \"stub-usage-count\"); if (!fs.existsSync(uf)) { fs.writeFileSync(uf, \"1\"); const dir0 = path.join(dataRoot, \"sessions\", \"ses_attempt1\", \"events\"); fs.mkdirSync(dir0, { recursive: true }); const u0 = { inputTokens: 150, cachedTokens: 40, cacheCreationTokens: 10, outputTokens: 25, durationMs: 1234 }; fs.writeFileSync(path.join(dir0, \"000000.jsonl\"), JSON.stringify({ v: 1, seq: ++seq, sessionId: \"ses_attempt1\", kind: \"usage\", at: Date.now(), data: u0 }) + String.fromCharCode(10)); process.exit(3); } }",
    "  if (req.method === \"POST\" && m) { const id = m[1]; const s = sessions.get(id); if (process.env.WICK_BENCH_STUB_HANG === \"1\") { fs.appendFileSync(path.join(path.dirname(dataRoot), \"stub-prompts.log\"), id + \"\\n\"); return Response.json({}, { status: 202 }); } const dir = path.join(dataRoot, \"sessions\", id, \"events\"); fs.mkdirSync(dir, { recursive: true }); const usage = { inputTokens: 150, cachedTokens: 40, cacheCreationTokens: 10, outputTokens: 25, durationMs: 1234, breakdown: { system: 10, toolDefinitions: 5, toolCalls: 0, toolResults: 120, compression: 10, conversation: 5, images: 0, imageCount: 0, estimatedTokens: 150 } }; const ev = (kind, data) => JSON.stringify({ v: 1, seq: ++seq, sessionId: id, kind, at: Date.now(), data }); fs.writeFileSync(path.join(dir, \"000000.jsonl\"), ev(\"prompt\", { text: \"x\" }) + \"\\n\" + ev(\"usage\", usage) + \"\\n\" + ev(\"assistantChunk\", { text: \"done\" }) + \"\\n\"); fs.writeFileSync(path.join(dataRoot, \"sessions\", id, \"meta.json\"), JSON.stringify({ id, model: (s && s.model) || \"stub/model\", promptHashes: hashes() })); const root = (projects.get(s && s.projectId) || {}).root; if (root) fs.writeFileSync(path.join(root, \"file.txt\"), \"fixed\\n\"); fs.appendFileSync(path.join(path.dirname(dataRoot), \"stub-prompts.log\"), id + \"\\n\"); return Response.json({}, { status: 202 }); }",
    "  return new Response(\"nf\", { status: 404 });",
    "} });",
    "console.log(\"stub-ready\");",
    "",
  ].join("\n");
}

if (process.argv.includes("--selftest")) {
  selftest().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
}

function perRepeat(rows: Row[], arm: string): { repeat: number; succ: number; cost: number; wall: number }[] {
  const byRepeat = new Map<number, { succ: number; cost: number; wall: number }>();
  for (const r of rows) {
    if (r.arm !== arm) continue;
    const cur = byRepeat.get(r.repeat) ?? { succ: 0, cost: 0, wall: 0 };
    if (r.success) cur.succ++;
    cur.cost += r.cost === null ? Number.POSITIVE_INFINITY : r.cost;
    cur.wall += r.wallMs;
    byRepeat.set(r.repeat, cur);
  }
  return [...byRepeat.entries()].sort((a, b) => a[0] - b[0]).map(([repeat, v]) => ({ repeat, ...v }));
}

function decide(rows: Row[]): string {
  const arms = [...new Set(rows.map((r) => r.arm))];
  if (!arms.includes("B") || arms.length < 2) return "no difference shown";
  const baselines = arms.filter((a) => a !== "B");
  const metricValues = (arm: string, key: "cost" | "wall") => perRepeat(rows, arm).map((v) => (v.succ === 0 || !Number.isFinite(v[key]) ? Number.POSITIVE_INFINITY : key === "cost" ? v.cost / v.succ : v.wall / v.succ));
  const baseCost = baselines.flatMap((a) => metricValues(a, "cost"));
  const baseWall = baselines.flatMap((a) => metricValues(a, "wall"));
  const bCost = metricValues("B", "cost");
  const bWall = metricValues("B", "wall");
  const better = (b: number[], base: number[]) => b.length > 0 && base.length > 0 && Math.max(...b) < Math.min(...base);
  const worse = (b: number[], base: number[]) => b.length > 0 && base.length > 0 && Math.min(...b) > Math.max(...base);
  const betterCost = better(bCost, baseCost);
  const betterWall = better(bWall, baseWall);
  const worseCost = worse(bCost, baseCost);
  const worseWall = worse(bWall, baseWall);
  const totalSucc = (arm: string) => perRepeat(rows, arm).reduce((n, v) => n + v.succ, 0);
  const guard = totalSucc("B") >= Math.min(...baselines.map(totalSucc)) - 2;
  if (guard && (betterCost || betterWall) && !worseCost && !worseWall) return "win";
  if (!guard || ((worseCost || worseWall) && !betterCost && !betterWall)) return "loss";
  return "no difference shown";
}

function armOrder(arms: string[], repeat: number, taskIdx: number): string[] {
  const k = ((repeat - 1 + taskIdx) % arms.length + arms.length) % arms.length;
  return [...arms.slice(k), ...arms.slice(0, k)];
}

function hashGuardOK(a: Record<string, string>, b: Record<string, string>): boolean {
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const k of keys) {
    if (OVERLAY_IDS.includes(k)) continue;
    if (a[k] !== b[k]) return false;
  }
  return true;
}

function costOf(t: { fresh: number; cached: number; cacheCreation: number; output: number }, price: Price | null): number | null {
  if (!price) return null;
  return (t.fresh * price.inputPerM + t.cached * price.cacheReadPerM + t.cacheCreation * price.cacheWritePerM + t.output * price.outputPerM) / 1_000_000;
}

function stopAfterRepeat1(rows: Row[], baselineArms: string[], longTasks: string[] = []): string | null {
  for (const arm of baselineArms) {
    const first = rows.filter((r) => r.arm === arm && r.repeat === 1);
    if (first.length === 0) continue;
    if (first.every((r) => r.success)) return "stop: arm " + arm + " passed all tasks in repeat 1";
    if (first.every((r) => !r.success)) return "stop: arm " + arm + " passed no tasks in repeat 1";
  }
  if (longTasks.length > 0) {
    const longRows = rows.filter((r) => r.repeat === 1 && longTasks.includes(r.task));
    if (longRows.length > 0 && longRows.every((r) => !r.nudgeSeen)) return "stop: long task triggered no nudge in repeat 1";
  }
  return null;
}

function shQuote(s: string): string {
  return "'" + s.replaceAll("'", "'\\''") + "'";
}

function gitTop(): string {
  const r = spawnSync("git", ["rev-parse", "--show-toplevel"], { encoding: "utf8" });
  return r.status === 0 ? r.stdout.trim() : process.cwd();
}

function loadTask(dir: string): TaskDef {
  const raw = JSON.parse(fs.readFileSync(path.join(dir, "task.json"), "utf8"));
  return { name: path.basename(dir), dir, commit: raw.commit, fixture: raw.fixture, prompt: String(raw.prompt ?? ""), setup: raw.setup, minutes: Number(raw.minutes ?? 10), long: raw.long === true };
}

function listTasks(tasksRoot: string): TaskDef[] {
  if (!fs.existsSync(tasksRoot)) return [];
  return fs.readdirSync(tasksRoot, { withFileTypes: true }).filter((d) => d.isDirectory() && fs.existsSync(path.join(tasksRoot, d.name, "task.json"))).map((d) => loadTask(path.join(tasksRoot, d.name))).sort((a, b) => a.name.localeCompare(b.name));
}

function makeWork(task: TaskDef, workDir: string, repoRoot: string): void {
  fs.mkdirSync(workDir, { recursive: true });
  if (task.commit) {
    const r = spawnSync("/bin/sh", ["-c", "git -C " + shQuote(repoRoot) + " archive " + shQuote(task.commit) + " | tar -x -C " + shQuote(workDir)], { encoding: "utf8", timeout: 300_000 });
    if (r.status !== 0) throw new Error("git archive failed for " + task.name + ": " + (r.stderr ?? "").slice(0, 400));
  } else if (task.fixture) {
    fs.cpSync(path.join(task.dir, task.fixture), workDir, { recursive: true });
  } else {
    throw new Error("task " + task.name + " has neither commit nor fixture");
  }
  const git = (args: string[]) => spawnSync("git", args, { cwd: workDir, encoding: "utf8" });
  git(["init", "-q"]);
  git(["config", "user.email", "bench@localhost"]);
  git(["config", "user.name", "bench"]);
  git(["add", "-A"]);
  git(["commit", "-qm", "base"]);
  if (task.setup) {
    const r = spawnSync("/bin/sh", ["-c", task.setup], { cwd: workDir, encoding: "utf8", timeout: task.minutes * 60_000, env: process.env });
    if (r.status !== 0) throw new Error("setup failed for " + task.name + ": " + (r.stderr ?? "").slice(0, 400));
  }
}

function runCheck(workDir: string, task: TaskDef, answerFile: string): boolean {
  const r = spawnSync("/bin/sh", [path.join(task.dir, "check.sh")], { cwd: workDir, encoding: "utf8", timeout: 300_000, env: { ...process.env, ANSWER_FILE: answerFile } });
  return r.status === 0;
}

function applyReference(workDir: string, task: TaskDef, answerFile: string): void {
  const patch = path.join(task.dir, "reference.patch");
  const txt = path.join(task.dir, "reference.txt");
  if (fs.existsSync(patch)) {
    let r = spawnSync("git", ["apply", patch], { cwd: workDir, encoding: "utf8" });
    if (r.status !== 0) r = spawnSync("/bin/sh", ["-c", "patch -p1 --forward < " + shQuote(patch)], { cwd: workDir, encoding: "utf8" });
    if (r.status !== 0) throw new Error("reference.patch failed for " + task.name);
  } else if (fs.existsSync(txt)) {
    fs.copyFileSync(txt, answerFile);
  }
}

function verifyTasks(tasksRoot: string, repoRoot: string = gitTop()): { name: string; untouchedFail: boolean; referencePass: boolean }[] {
  const out: { name: string; untouchedFail: boolean; referencePass: boolean }[] = [];
  for (const task of listTasks(tasksRoot)) {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "wick-bench-verify-"));
    try {
      const workDir = path.join(tmp, "work");
      const answerFile = path.join(tmp, "answer.txt");
      fs.writeFileSync(answerFile, "");
      makeWork(task, workDir, repoRoot);
      const untouchedFail = !runCheck(workDir, task, answerFile);
      applyReference(workDir, task, answerFile);
      const referencePass = runCheck(workDir, task, answerFile);
      out.push({ name: task.name, untouchedFail, referencePass });
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
  }
  return out;
}

function discoverPiDir(liveData: string): string | null {
  try {
    const real = fs.realpathSync(liveData);
    const piRoot = path.join(real, "pi");
    if (!fs.existsSync(piRoot)) return null;
    const versions = fs.readdirSync(piRoot, { withFileTypes: true }).filter((d) => d.isDirectory() && fs.existsSync(path.join(piRoot, d.name, "pi"))).map((d) => d.name).sort();
    const last = versions[versions.length - 1];
    return last ? path.join(piRoot, last) : null;
  } catch {
    return null;
  }
}

function bwrapArgs(runDir: string, workDir: string, extra: { taskDir?: string; liveData?: string; binPath?: string; stubEnv?: Record<string, string> }): string[] {
  const home = os.homedir();
  const bunDir = path.join(home, ".bun");
  const skillsDir = path.join(home, ".agents", "skills");
  const piDir = extra.liveData ? discoverPiDir(extra.liveData) : null;
  const args: string[] = ["bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/root", "--tmpfs", "/tmp", "--tmpfs", "/home"];
  if (fs.existsSync("/opt/emberloop-rs")) args.push("--tmpfs", "/opt/emberloop-rs");
  args.push("--ro-bind", bunDir, bunDir, "--ro-bind", skillsDir, skillsDir);
  if (piDir) args.push("--ro-bind", piDir, piDir);
  args.push("--bind", runDir, runDir);
  args.push("--ro-bind", skillsDir, path.join(runDir, "home", ".agents", "skills"));
  if (extra.binPath) args.push("--ro-bind", extra.binPath, path.join(runDir, "bin", "wick"));
  if (extra.taskDir) args.push("--ro-bind", extra.taskDir, extra.taskDir);
  args.push("--clearenv", "--setenv", "PATH", bunDir + "/bin:/usr/local/bin:/usr/bin:/bin", "--setenv", "HOME", path.join(runDir, "home"));
  if (piDir) args.push("--setenv", "WICK_PI_BIN", path.join(piDir, "pi"));
  if (extra.stubEnv) for (const [k, v] of Object.entries(extra.stubEnv)) args.push("--setenv", k, v);
  args.push("--chdir", workDir);
  return args;
}

async function bwrapProbe(tmp: string, liveData: string): Promise<string> {
  if (spawnSync("which", ["bwrap"], { encoding: "utf8" }).status !== 0) return "skip";
  const runDir = path.join(tmp, "probe-run");
  fs.mkdirSync(path.join(runDir, "home"), { recursive: true });
  const hiddenTasks = path.join(tmp, "hidden-tasks");
  fs.mkdirSync(hiddenTasks, { recursive: true });
  fs.writeFileSync(path.join(hiddenTasks, "task.json"), "{}\n");
  const oldSessions = path.join(liveData, "sessions", "ses_old_probe");
  fs.mkdirSync(oldSessions, { recursive: true });
  fs.writeFileSync(path.join(oldSessions, "meta.json"), "{}\n");
  const checkout = gitTop();
  const skillsRoot = path.join(os.homedir(), ".agents", "skills");
  let skillFile = "";
  for (const e of fs.readdirSync(skillsRoot, { withFileTypes: true })) {
    if (!e.isDirectory()) continue;
    const md = fs.readdirSync(path.join(skillsRoot, e.name)).filter((f) => f.endsWith(".md")).sort();
    if (md[0]) { skillFile = path.join(skillsRoot, e.name, md[0]); break; }
  }
  const linkPath = path.join(os.homedir(), ".local", "share", "wick-loop", "sessions", "ses_old_probe");
  const checks = [
    "test ! -e " + shQuote(checkout + "/AGENTS.md"),
    "test ! -e " + shQuote(hiddenTasks),
    "test ! -e " + shQuote(oldSessions),
    "test ! -e " + shQuote(linkPath),
    "test -z \"$WICK_BENCH_SECRET\"",
  ];
  if (fs.existsSync("/opt/emberloop-rs")) checks.push("test ! -e /opt/emberloop-rs/AGENTS.md");
  if (skillFile) checks.push("head -c 1 " + shQuote(skillFile) + " >/dev/null");
  if (skillFile) checks.push("head -c 1 \"$HOME/.agents/skills/" + path.relative(skillsRoot, skillFile) + "\" >/dev/null");
  checks.push("! touch /root/.agents/skills/probe-x 2>/dev/null", "test ! -e /root/.agents/skills/probe-x", "touch \"$1/probe-ok\"");
  const script = checks.join(" && ");
  const r = spawnSync("bwrap", [...bwrapArgs(runDir, runDir, { liveData }).slice(1), "/bin/sh", "-c", script, "sh", runDir], { encoding: "utf8", timeout: 30_000, env: { ...process.env, WICK_BENCH_SECRET: "leak" } });
  return r.status === 0 && fs.existsSync(path.join(runDir, "probe-ok")) ? "pass" : "fail";
}

function loadRowsFromFile(file: string): Row[] {
  if (!fs.existsSync(file)) return [];
  return fs.readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l) as Row);
}
function loadRows(expDir: string): Row[] { return loadRowsFromFile(path.join(expDir, "results.jsonl")); }

function pricedTotal(benchRoot: string): number {
  const runsDir = path.join(benchRoot, "runs");
  if (!fs.existsSync(runsDir)) return 0;
  let total = 0;
  for (const entry of fs.readdirSync(runsDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    for (const r of loadRows(path.join(runsDir, entry.name))) total += r.cost ?? 0;
  }
  return total;
}

function rowKey(r: { experiment: string; arm: string; task: string; repeat: number }): string {
  return [r.experiment, r.arm, r.task, String(r.repeat)].join("\u0000");
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.listen(0, "127.0.0.1", () => {
      const port = (srv.address() as net.AddressInfo).port;
      srv.close(() => resolve(port));
    });
    srv.on("error", reject);
  });
}

function sleep(ms: number): Promise<void> {
  return new Promise((r) => setTimeout(r, ms));
}

interface EventTotals { fresh: number; cached: number; cacheCreation: number; output: number; modelMs: number; calls: number; inputTotal: number; nudgeSeen: boolean; answerText: string }

function readEvents(dataRoot: string, mainId: string): EventTotals {
  const totals: EventTotals = { fresh: 0, cached: 0, cacheCreation: 0, output: 0, modelMs: 0, calls: 0, inputTotal: 0, nudgeSeen: false, answerText: "" };
  const sessionsDir = path.join(dataRoot, "sessions");
  if (!fs.existsSync(sessionsDir)) return totals;
  const chunks: { seq: number; text: string }[] = [];
  for (const sid of fs.readdirSync(sessionsDir)) {
    const evDir = path.join(sessionsDir, sid, "events");
    if (!fs.existsSync(evDir)) continue;
    for (const file of fs.readdirSync(evDir).sort()) {
      if (!file.endsWith(".jsonl")) continue;
      for (const line of fs.readFileSync(path.join(evDir, file), "utf8").split("\n")) {
        if (!line.trim()) continue;
        let ev: { seq?: number; sessionId?: string; kind?: string; data?: Record<string, unknown> };
        try { ev = JSON.parse(line); } catch { continue; }
        const data = ev.data ?? {};
        if (ev.kind === "steerDelivered") totals.nudgeSeen = true;
        if (ev.kind === "assistantChunk" && ev.sessionId === mainId && typeof data.text === "string") chunks.push({ seq: Number(ev.seq ?? 0), text: data.text });
        if (ev.kind === "usage") {
          const n = (k: string) => Number(data[k] ?? 0) || 0;
          const input = n("inputTokens");
          const cached = n("cachedTokens");
          const creation = n("cacheCreationTokens");
          totals.cached += cached;
          totals.cacheCreation += creation;
          totals.fresh += Math.max(0, input - cached - creation);
          totals.output += n("outputTokens");
          totals.modelMs += n("durationMs");
          totals.calls++;
          totals.inputTotal += input;
        }
      }
    }
  }
  chunks.sort((a, b) => a.seq - b.seq);
  totals.answerText = chunks.map((c) => c.text).join("");
  return totals;
}

function latestEventMtime(dataRoot: string): number {
  const sessionsDir = path.join(dataRoot, "sessions");
  if (!fs.existsSync(sessionsDir)) return 0;
  let latest = 0;
  for (const sid of fs.readdirSync(sessionsDir)) {
    const evDir = path.join(sessionsDir, sid, "events");
    if (!fs.existsSync(evDir)) continue;
    for (const file of fs.readdirSync(evDir)) {
      try { latest = Math.max(latest, fs.statSync(path.join(evDir, file)).mtimeMs); } catch { }
    }
  }
  return latest;
}

function killProc(child: ReturnType<typeof spawn>): void {
  if (child.pid) {
    try { process.kill(-child.pid, "SIGKILL"); return; } catch { }
  }
  try { child.kill("SIGKILL"); } catch { }
}

async function postJson(port: number, p: string, body: unknown): Promise<{ status: number; json: Record<string, unknown> }> {
  const res = await fetch("http://127.0.0.1:" + port + p, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  const text = await res.text();
  let json: Record<string, unknown> = {};
  try { json = JSON.parse(text) as Record<string, unknown>; } catch { }
  if (res.status >= 400) throw new Error("POST " + p + " -> " + res.status + ": " + text.slice(0, 300));
  return { status: res.status, json };
}

async function waitHealth(port: number, child: ReturnType<typeof spawn>, timeoutMs: number): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error("daemon exited early with code " + child.exitCode);
    try {
      const res = await fetch("http://127.0.0.1:" + port + "/api/projects");
      if (res.status < 500) return;
    } catch { }
    await sleep(200);
  }
  throw new Error("daemon did not become healthy in " + timeoutMs + "ms");
}

function cataloguePrice(liveData: string, model: string): Price | null {
  try {
    const list = JSON.parse(fs.readFileSync(path.join(liveData, "models", "catalogue.json"), "utf8")) as { id: string; cost?: Price }[];
    const found = list.find((e) => e.id === model);
    return found?.cost ?? null;
  } catch {
    return null;
  }
}

function findKeys(liveConfig: string): string {
  const primary = path.join(liveConfig, "keys.json");
  if (fs.existsSync(primary)) return primary;
  const alt = path.join(os.homedir(), ".config", "emberloop-rs", "keys.json");
  if (fs.existsSync(alt)) return alt;
  throw new Error("keys.json not found at " + primary + " or " + alt);
}

var activeConfig: string | null = null;
var activeChild: ReturnType<typeof spawn> | null = null;

async function runOne(exp: Experiment, task: TaskDef, armName: string, armDef: ArmDef, repeat: number, expDir: string, opts: RunOpts, ctx: { price: Price | null; tasksSha: string; binarySha: string }): Promise<Row> {
  const configRoot = path.join(expDir, task.name + "-" + armName + "-r" + repeat, "config");
  activeConfig = configRoot;
  try {
    return await runOneInner(exp, task, armName, armDef, repeat, expDir, opts, ctx);
  } finally {
    activeConfig = null;
    fs.rmSync(configRoot, { recursive: true, force: true });
  }
}

async function runOneInner(exp: Experiment, task: TaskDef, armName: string, armDef: ArmDef, repeat: number, expDir: string, opts: RunOpts, ctx: { price: Price | null; tasksSha: string; binarySha: string }): Promise<Row> {
  const runDir = path.join(expDir, task.name + "-" + armName + "-r" + repeat);
  const dataRoot = path.join(runDir, "data");
  const configRoot = path.join(runDir, "config");
  const workDir = path.join(runDir, "work");
  fs.rmSync(dataRoot, { recursive: true, force: true });
  fs.rmSync(configRoot, { recursive: true, force: true });
  fs.rmSync(workDir, { recursive: true, force: true });
  fs.mkdirSync(path.join(runDir, "home"), { recursive: true });
  fs.mkdirSync(path.join(dataRoot, "models"), { recursive: true });
  fs.mkdirSync(path.join(configRoot, "prompts"), { recursive: true });
  makeWork(task, workDir, opts.repoRoot);
  const settings = JSON.parse(fs.readFileSync(path.join(opts.liveData, "settings.json"), "utf8")) as Record<string, unknown>;
  Object.assign(settings, armDef.settings);
  fs.writeFileSync(path.join(dataRoot, "settings.json"), JSON.stringify(settings));
  fs.copyFileSync(path.join(opts.liveData, "models", "catalogue.json"), path.join(dataRoot, "models", "catalogue.json"));
  fs.copyFileSync(findKeys(opts.liveConfig), path.join(configRoot, "keys.json"));
  fs.chmodSync(path.join(configRoot, "keys.json"), 0o600);
  for (const [id, text] of Object.entries(armDef.prompts)) fs.writeFileSync(path.join(configRoot, "prompts", id + ".md"), text);
  fs.mkdirSync(path.join(runDir, "bin"), { recursive: true });
  const port = await freePort();
  const daemonArgs = ["--data-root", dataRoot, "--config-root", configRoot, "--port", String(port), "--host", "127.0.0.1"];
  let child: ReturnType<typeof spawn>;
  if (opts.sandbox) {
    const argv = [...bwrapArgs(runDir, workDir, { liveData: opts.liveData, binPath: opts.bin, stubEnv: opts.stubEnv }).slice(1), path.join(runDir, "bin", "wick"), ...daemonArgs];
    child = spawn("bwrap", argv, { detached: true, stdio: "ignore" });
  } else {
    child = spawn(opts.bin, daemonArgs, { detached: true, stdio: "ignore", env: { ...process.env, ...(opts.stubEnv ?? {}) } });
  }
  activeChild = child;
  let endReason = "idle";
  let mainId = "";
  let wallMs = 0;
  const started = Date.now();
  try {
    await waitHealth(port, child, 60_000);
    const proj = await postJson(port, "/api/projects", { name: exp.name + "-" + task.name, root: workDir });
    const projectId = String(proj.json.id ?? "");
    if (!projectId) throw new Error("create project returned no id");
    const ses = await postJson(port, "/api/sessions", { projectId, title: task.name, model: MODEL });
    mainId = String(ses.json.id ?? "");
    if (!mainId) throw new Error("create session returned no id");
    await postJson(port, "/api/sessions/" + mainId + "/prompt?async=true", { text: task.prompt });
    const deadline = started + task.minutes * 60_000;
    const pollMs = Math.max(50, Math.min(250, Math.floor(opts.idleMs / 4)));
    let lastMtime = 0;
    let quietSince = Date.now();
    for (;;) {
      await sleep(pollMs);
      if (child.exitCode !== null) { endReason = "error"; break; }
      const mtime = latestEventMtime(dataRoot);
      if (mtime !== lastMtime) { lastMtime = mtime; quietSince = Date.now(); }
      const totals = readEvents(dataRoot, mainId);
      if (totals.inputTotal > TOKEN_CAP) { endReason = "limit"; break; }
      if (Date.now() >= deadline) { endReason = "limit"; break; }
      if (lastMtime > 0 && Date.now() - quietSince >= opts.idleMs) { endReason = "idle"; break; }
    }
  } catch {
    endReason = "error";
  } finally {
    killProc(child); if (activeChild === child) activeChild = null;
  }
  wallMs = Math.max(0, Date.now() - started - (endReason === "idle" ? opts.idleMs : 0));
  const totals = readEvents(dataRoot, mainId);
  let promptHashes: Record<string, string> = {};
  try {
    const meta = JSON.parse(fs.readFileSync(path.join(dataRoot, "sessions", mainId, "meta.json"), "utf8")) as { promptHashes?: Record<string, string> };
    promptHashes = meta.promptHashes ?? {};
  } catch { }
  const answerFile = path.join(runDir, "answer.txt");
  fs.writeFileSync(answerFile, totals.answerText);
  let success = false;
  if (endReason === "idle") {
    if (opts.sandbox) {
      const argv = [...bwrapArgs(runDir, workDir, { taskDir: task.dir, liveData: opts.liveData, stubEnv: { ANSWER_FILE: answerFile } }).slice(1), "/bin/sh", path.join(task.dir, "check.sh")];
      const r = spawnSync("bwrap", argv, { encoding: "utf8", timeout: 300_000, env: { ...process.env, ANSWER_FILE: answerFile } });
      success = r.status === 0;
    } else {
      success = runCheck(workDir, task, answerFile);
    }
  }
  const cost = costOf({ fresh: totals.fresh, cached: totals.cached, cacheCreation: totals.cacheCreation, output: totals.output }, ctx.price);
  const row: Row = {
    experiment: exp.name, arm: armName, task: task.name, repeat, success, endReason, wallMs,
    modelMs: totals.modelMs, calls: totals.calls, fresh: totals.fresh, cached: totals.cached,
    cacheCreation: totals.cacheCreation, output: totals.output, cost, promptHashes, nudgeSeen: totals.nudgeSeen,
    sha256: { binary: ctx.binarySha, settings: sha256(fs.readFileSync(path.join(dataRoot, "settings.json"))), tasks: ctx.tasksSha },
  };
  return row;
}

async function runExperiment(exp: Experiment, opts: RunOpts): Promise<Row[]> {
  const expDir = path.join(opts.benchRoot, "runs", exp.name);
  fs.mkdirSync(expDir, { recursive: true });
  for (const entry of fs.readdirSync(expDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    for (const sub of ["config", "data", "work"]) fs.rmSync(path.join(expDir, entry.name, sub), { recursive: true, force: true });
  }
  const tasks = listTasks(exp.tasksRoot).filter((t) => !opts.only || opts.only.split(",").includes(t.name));
  if (tasks.length === 0) throw new Error("no tasks under " + exp.tasksRoot);
  const price = cataloguePrice(opts.liveData, MODEL);
  const tasksSha = sha256(tasks.map((t) => t.name + "\u0000" + fs.readFileSync(path.join(t.dir, "task.json"), "utf8") + "\u0000" + fs.readFileSync(path.join(t.dir, "check.sh"), "utf8")).join("\u0000"));
  const binarySha = sha256(fs.readFileSync(opts.bin));
  const ctx = { price, tasksSha, binarySha };
  const rows = loadRows(expDir);
  const done = new Set(rows.filter((r) => r.endReason !== "error").map(rowKey));
  const longTasks = tasks.filter((t) => t.long).map((t) => t.name);
  const baselineArms = exp.armNames.filter((a) => a !== "B");
  const appendRow = (row: Row, markDone = true) => {
    fs.appendFileSync(path.join(expDir, "results.jsonl"), JSON.stringify(row) + "\n");
    rows.push(row);
    if (markDone) done.add(rowKey(row));
  };
  const checkHashGuard = () => {
    const baseRep = rows.find((r) => r.arm !== "B");
    const bRep = rows.find((r) => r.arm === "B");
    if (baseRep && bRep && !hashGuardOK(baseRep.promptHashes, bRep.promptHashes)) {
      throw new Error("prompt hashes differ beyond overlay ids " + OVERLAY_IDS.join(",") + ": baseline " + JSON.stringify(baseRep.promptHashes) + " vs B " + JSON.stringify(bRep.promptHashes));
    }
  };
  let stopped = false;
  for (let repeat = 1; repeat <= exp.repeats && !stopped; repeat++) {
    for (let taskIdx = 0; taskIdx < tasks.length && !stopped; taskIdx++) {
      const task = tasks[taskIdx];
      for (const armName of armOrder(exp.armNames, repeat, taskIdx)) {
        const key = rowKey({ experiment: exp.name, arm: armName, task: task.name, repeat });
        if (done.has(key)) continue;
        const armDef = exp.arms[armName] ?? { settings: {}, prompts: {} };
        const guardPriced = (inflight: number) => {
          const total = pricedTotal(opts.benchRoot) + inflight;
          if (total >= PRICE_STOP_USD) throw new Error("priced stop: $" + total.toFixed(2) + " already spent across experiments; refusing run " + rowKey({ experiment: exp.name, arm: armName, task: task.name, repeat }));
        };
        guardPriced(0);
        let row = await runOne(exp, task, armName, armDef, repeat, expDir, opts, ctx);
        if (row.endReason === "error") {
          console.log("error row, retrying once:", rowKey(row));
          guardPriced(row.cost ?? 0);
          appendRow(row, false);
          row = await runOne(exp, task, armName, armDef, repeat, expDir, opts, ctx);
          appendRow(row, row.endReason !== "error");
          checkHashGuard();
          if (row.endReason === "error") throw new Error("daemon/provider error twice at " + rowKey(row) + "; stopping experiment");
        } else {
          appendRow(row);
          checkHashGuard();
        }
      }
    }
    if (repeat === 1) {
      const reason = stopAfterRepeat1(rows, baselineArms, longTasks);
      if (reason) {
        fs.writeFileSync(path.join(expDir, "stop.txt"), reason + "\n");
        console.log(reason);
        stopped = true;
      }
    }
  }
  return rows;
}

function flagValue(args: string[], name: string): string | undefined {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : undefined;
}

async function main(): Promise<void> {
  const args = process.argv.slice(2);
  const cmd = args[0];
  const benchRoot = process.env.WICK_BENCH_ROOT ?? path.join(os.homedir(), ".local", "share", "wick-bench");
  if (cmd === "verify") {
    const roots = args.slice(1).filter((a) => !a.startsWith("-"));
    const taskRoots = roots.length > 0 ? roots : [path.join(benchRoot, "tasks"), path.join(benchRoot, "held-back")].filter((r) => fs.existsSync(r));
    let bad = 0;
    for (const root of taskRoots) {
      for (const v of verifyTasks(root)) {
        console.log(v.name, "untouchedFail=" + v.untouchedFail, "referencePass=" + v.referencePass);
        if (!v.untouchedFail || !v.referencePass) bad++;
      }
    }
    if (bad > 0) process.exit(1);
    return;
  }
  if (cmd === "run") {
    const expArg = args.slice(1).find((a) => !a.startsWith("-"));
    if (!expArg) throw new Error("run needs <experiment.json>");
    const raw = JSON.parse(fs.readFileSync(expArg, "utf8")) as Partial<Experiment>;
    if (!raw.name) throw new Error("experiment.json needs a name");
    const expDir = path.join(benchRoot, "runs", raw.name);
    fs.mkdirSync(expDir, { recursive: true });
    const saved = path.join(expDir, "experiment.json");
    if (!fs.existsSync(saved)) {
      const exp0: Experiment = { name: raw.name, tasksRoot: raw.tasksRoot ?? path.join(benchRoot, "tasks"), arms: raw.arms ?? defaultArms(), armNames: raw.armNames ?? ["A1", "A2", "B"], repeats: raw.repeats ?? 3 };
      fs.writeFileSync(saved, JSON.stringify(exp0, null, 2));
    }
    const exp = JSON.parse(fs.readFileSync(saved, "utf8")) as Experiment;
    if (args.includes("--held-back")) exp.tasksRoot = path.join(benchRoot, "held-back");
    const repeatsFlag = flagValue(args, "--repeats");
    if (repeatsFlag) exp.repeats = Number(repeatsFlag);
    const bwrapOk = spawnSync("which", ["bwrap"], { encoding: "utf8" }).status === 0;
    const onSignal = () => { if (activeChild) killProc(activeChild); if (activeConfig) fs.rmSync(activeConfig, { recursive: true, force: true }); process.exit(130); };
    process.on("SIGINT", onSignal);
    process.on("SIGTERM", onSignal);
    const opts: RunOpts = {
      benchRoot,
      bin: process.env.WICK_BENCH_BIN ?? path.join(gitTop(), "target", "release", "wick"),
      liveData: process.env.WICK_BENCH_LIVE_DATA ?? path.join(os.homedir(), ".local", "share", "wick-loop"),
      liveConfig: process.env.WICK_BENCH_LIVE_CONFIG ?? path.join(os.homedir(), ".config", "wick-loop"),
      repoRoot: gitTop(),
      idleMs: Number(process.env.WICK_BENCH_IDLE_MS ?? "20000"),
      sandbox: process.env.WICK_BENCH_NO_SANDBOX !== "1" && bwrapOk,
      only: flagValue(args, "--only"),
    };
    const rows = await runExperiment(exp, opts);
    console.log("rows:", rows.length, "in", path.join(expDir, "results.jsonl"));
    return;
  }
  if (cmd === "report") {
    const file = args.slice(1).find((a) => !a.startsWith("-"));
    if (!file) throw new Error("report needs <results.jsonl>");
    const rows = loadRowsFromFile(file);
    for (const arm of [...new Set(rows.map((r) => r.arm))].sort()) {
      for (const v of perRepeat(rows, arm)) {
        const cps = v.succ === 0 ? "inf" : (v.cost / v.succ).toFixed(6);
        const wps = v.succ === 0 ? "inf" : String(Math.round(v.wall / v.succ));
        console.log(arm, "repeat", v.repeat, "success", v.succ, "cost/success", cps, "wallMs/success", wps);
      }
    }
    const priced = rows.reduce((n, r) => n + (r.cost ?? 0), 0);
    const unpriced = rows.filter((r) => r.cost === null).length;
    console.log("priced cost $", priced.toFixed(4), "unpriced rows", unpriced);
    console.log("verdict:", decide(rows));
    const held = flagValue(args, "--held-back");
    if (held) {
      const names = held.split(",").filter(Boolean);
      console.log("held-back verdict:", decide(rows.filter((r) => names.includes(r.task))));
    }
    return;
  }
  console.error("usage: bench.ts verify [task-root...] | run <experiment.json> [--only <task>] [--repeats N] [--held-back] | report <results.jsonl> [--held-back a,b] | --selftest");
  process.exit(2);
}

if (!process.argv.includes("--selftest") && process.argv[2]) {
  main().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
}
