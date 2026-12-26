#!/usr/bin/env bun
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as net from "node:net";
import * as os from "node:os";
import * as path from "node:path";

const OVERLAY_IDS = ["model.muse-ember", "nudge.model.muse-ember"];
const PROJECT_PATH_IDS = ["policy", "policy.goldfish"];
const MODEL = "opencode-go/muse-ember-1.1";
const TOKEN_CAP = 10_000_000;
const PRICE_STOP_USD = 5;
const MEM_FLOOR_KB = 1.5 * 1024 * 1024;

interface Price { inputPerM: number; outputPerM: number; cacheReadPerM: number; cacheWritePerM: number }
interface ArmDef { settings: Record<string, unknown>; prompts: Record<string, string> }
interface TaskDef { name: string; dir: string; commit?: string; fixture?: string; prompt: string; setup?: string; minutes: number; long?: boolean }
interface Row { experiment: string; arm: string; task: string; repeat: number; success: boolean; endReason: string; wallMs: number; modelMs: number; calls: number; fresh: number; cached: number; cacheCreation: number; output: number; cost: number | null; promptHashes: Record<string, string>; nudgeSeen: boolean; sha256: { binary: string; settings: string; tasks: string } }
interface RunOpts { benchRoot: string; bin: string; liveData: string; liveConfig: string; repoRoot: string; idleMs: number; sandbox: boolean; stubEnv?: Record<string, string>; only?: string }
interface MemoryOpts extends RunOpts { mcp?: boolean; meminfoPath?: string; memoryCounts?: number[]; memoryRepeats?: number; harness?: string }
interface Experiment { name: string; tasksRoot: string; arms: Record<string, ArmDef>; armNames: string[]; repeats: number; waiveLongNudgeStop?: boolean; waiveAllOrNoneStop?: boolean }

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
  ok(!hashGuardOK({ p: "1" }, { p: "2" }), "hash guard other id differs refused");
  ok(hashGuardOK({ policy: "1" }, { policy: "2" }), "hash guard policy project path differs ok");
  ok(hashGuardOK({ "policy.goldfish": "1" }, { "policy.goldfish": "2" }), "hash guard goldfish policy project path differs ok");
  ok(!hashGuardOK({ policy: "1" }, {}), "hash guard policy missing one side refused");
  ok(hashGuardOK({ p: "1" }, { p: "1" }), "hash guard identical ok");
  ok(approx(costOf({ fresh: 100, cached: 40, cacheCreation: 10, output: 25 }, { inputPerM: 1, outputPerM: 2, cacheReadPerM: 0.1, cacheWritePerM: 0 }), 0.000154), "costOf priced");
  ok(costOf({ fresh: 1, cached: 0, cacheCreation: 0, output: 0 }, null) === null, "costOf unpriced null");
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "wick-bench-selftest-"));
    const evDir = path.join(tmp, "ev-data", "sessions", "ses_main", "events");
    fs.mkdirSync(evDir, { recursive: true });
    fs.writeFileSync(path.join(evDir, "000000.jsonl"), JSON.stringify({ v: 1, seq: 1, sessionId: "ses_main", kind: "steerDelivered", at: 1, data: { kind: "steer", text: "hi" } }) + "\n");
    ok(readEvents(path.join(tmp, "ev-data"), "ses_main").nudgeSeen === false, "unrelated steer does not count as nudge");
    fs.appendFileSync(path.join(evDir, "000000.jsonl"), JSON.stringify({ v: 1, seq: 2, sessionId: "ses_main", kind: "compression", at: 2, data: { action: "nudge", kind: "first" } }) + "\n");
    ok(readEvents(path.join(tmp, "ev-data"), "ses_main").nudgeSeen === true, "compression nudge event counts");
    fs.appendFileSync(path.join(evDir, "000000.jsonl"), JSON.stringify({ v: 1, seq: 3, sessionId: "ses_main", kind: "assistant_chunk", at: 3, data: { text: "done" } }) + "\n");
    ok(readEvents(path.join(tmp, "ev-data"), "ses_main").answerText === "done", "assistant_chunk events form the answer");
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
    const opts: RunOpts = { benchRoot: path.join(tmp, "bench"), bin: stub, liveData, liveConfig, repoRoot: tmp, idleMs: 60, sandbox: false };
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
    let nohashThrew = false;
    try { await runExperiment({ name: "nohash-exp", tasksRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_NOHASH: "1" } }); } catch (e) { nohashThrew = /error twice/.test(String(e)); }
    const nohashRows = loadRows(path.join(opts.benchRoot, "runs", "nohash-exp"));
    ok(nohashThrew && nohashRows.length === 2 && nohashRows.every((r) => r.endReason === "error"), "missing prompt hashes stop run as error");
    const ansRoot = path.join(tmp, "ans-tasks");
    fs.mkdirSync(path.join(ansRoot, "ans", "fx"), { recursive: true });
    fs.writeFileSync(path.join(ansRoot, "ans", "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(ansRoot, "ans", "task.json"), JSON.stringify({ fixture: "fx", prompt: "answer", minutes: 1 }));
    fs.writeFileSync(path.join(ansRoot, "ans", "check.sh"), "grep -qx done \"$ANSWER_FILE\"\n");
    fs.writeFileSync(path.join(ansRoot, "ans", "reference.txt"), "done\n");
    let ansThrew = false;
    try { await runExperiment({ name: "ans-exp", tasksRoot: ansRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_NOANSWER: "1" } }); } catch { ansThrew = true; }
    const ansRows = loadRows(path.join(opts.benchRoot, "runs", "ans-exp"));
    ok(ansThrew && ansRows.length === 2 && ansRows.every((r) => r.endReason === "error" && !r.success), "empty answer on reference task is error, not failed task");
    const slowRows = await runExperiment({ name: "slow-exp", tasksRoot: ansRoot, arms: defaultArms(), armNames: ["A1"], repeats: 1 }, { ...opts, stubEnv: { WICK_BENCH_STUB_SLOW: "1" } });
    ok(slowRows.length === 1 && slowRows[0].endReason === "idle" && slowRows[0].success, "tool call quiet longer than idleMs is not cut off");
    ok(median([3, 1, 2]) === 2 && median([1, 2, 3, 4]) === 2.5, "median of repeats");
    ok(memAvailableKb("MemAvailable:  1572863 kB\n") < MEM_FLOOR_KB && memAvailableKb("MemAvailable: 1572864 kB\n") >= MEM_FLOOR_KB, "memory floor 1.5GB boundary");
    const strippedMcp = JSON.parse(stripFigcraft("{\"mcpServers\":{\"figcraft\":{\"command\":\"x\"},\"keep\":{\"command\":\"y\"}}}" ));
    ok(strippedMcp.mcpServers.figcraft.enabled === false && strippedMcp.mcpServers.keep.command === "y", "figcraft disabled in mcp copy, not deleted (ensure re-inserts)");
    const precs: ProcRec[] = [
      { pid: 100, ppid: 1, cmdline: "wick --data-root /x --config-root /y", pssKb: 1000 },
      { pid: 101, ppid: 100, cmdline: "/opt/pi/pi serve", pssKb: 2000 },
      { pid: 102, ppid: 101, cmdline: "wick mcp serve", pssKb: 300 },
      { pid: 103, ppid: 101, cmdline: "python3 -", pssKb: 400 },
      { pid: 104, ppid: 101, cmdline: "npx -y some-mcp-server", pssKb: 500 },
      { pid: 105, ppid: 104, cmdline: "node server.js", pssKb: 100 },
      { pid: 107, ppid: 101, cmdline: "/opt/earshot/bin/python -m earshot mcp", pssKb: 700 },
      { pid: 106, ppid: 100, cmdline: "sleep 5", pssKb: 50 },
      { pid: 200, ppid: 1, cmdline: "unrelated", pssKb: 999 },
    ];
    const pdesc = descendantsOf(100, precs);
    const pgroups = groupPss(pdesc, 100, [{ name: "some-mcp-server", command: "npx" }, { name: "earshot", command: "/opt/earshot/bin/python" }]);
    ok(pdesc.length === 8 && pgroups.daemon === 1000 && pgroups.harness === 2000 && pgroups["wick mcp"] === 300 && pgroups.python === 400 && pgroups.external === 1300 && pgroups.other === 50, "process grouping counts every descendant once, external children inherit");
    const hrecs: ProcRec[] = [
      { pid: 300, ppid: 1, cmdline: "wick --data-root /x", pssKb: 10 },
      { pid: 301, ppid: 300, cmdline: "python3 /opt/agy/agy_acp_server.par serve", pssKb: 20 },
      { pid: 302, ppid: 301, cmdline: "/opt/agy/localharness_external run", pssKb: 30 },
      { pid: 303, ppid: 300, cmdline: "/opt/claude/claude -p --allowedTools mcp__wick --strict-mcp-config --mcp-config {\"command\":\"/x/wick\",\"args\":[\"mcp\"]}", pssKb: 40 },
      { pid: 304, ppid: 303, cmdline: "/x/wick --config-root /c mcp --root /w", pssKb: 50 },
    ];
    const hg = groupPss(descendantsOf(300, hrecs), 300, []);
    ok(hg.harness === 90 && hg.python === 0 && hg.daemon === 10 && hg["wick mcp"] === 50, "agy and claude group as harness even when claude cmdline embeds wick mcp config");
    ok(modelForHarness("claude").startsWith("claude/") && modelForHarness("agy").startsWith("gemini-") && modelForHarness("pi") === "opencode-go/hy4-flash", "cheapest model per harness");
    let bogusHarness = false;
    try { modelForHarness("bogus"); } catch { bogusHarness = true; }
    ok(bogusHarness, "unknown harness refused");
    const liveClaudeHome = path.join(tmp, "live-data", "claude-homes", "default");
    fs.mkdirSync(liveClaudeHome, { recursive: true });
    fs.writeFileSync(path.join(liveClaudeHome, ".credentials.json"), "{\"token\":1}");
    const benchDataRoot = path.join(tmp, "link-data");
    linkAccountHomes("claude", benchDataRoot, path.join(tmp, "link-config"), path.join(tmp, "live-data"), path.join(tmp, "live-config-x"));
    ok(fs.lstatSync(path.join(benchDataRoot, "claude-homes", "default")).isSymbolicLink() && fs.readFileSync(path.join(benchDataRoot, "claude-homes", "default", ".credentials.json"), "utf8") === "{\"token\":1}", "claude account linked, never copied");
    let noAccount = false;
    try { linkAccountHomes("agy", benchDataRoot, path.join(tmp, "link-config"), path.join(tmp, "live-data"), path.join(tmp, "live-config-x")); } catch (e) { noAccount = /no live agy account/.test(String(e)); }
    ok(noAccount, "missing agy account refused");
    const liveAgyHome = path.join(tmp, "live-config", "accounts", "agy", "default");
    fs.mkdirSync(path.join(liveAgyHome, "antigravity-acp"), { recursive: true });
    fs.writeFileSync(path.join(liveAgyHome, "antigravity-acp", "acp_token.json"), "{\"token\":3}");
    linkAccountHomes("agy", benchDataRoot, path.join(tmp, "link-config"), path.join(tmp, "live-data"), path.join(tmp, "live-config"));
    ok(fs.lstatSync(path.join(tmp, "link-config", "accounts", "agy", "default")).isSymbolicLink(), "agy account linked, never copied");
    const memBinds = memoryBindDirs("agy", path.join(tmp, "live-data"), path.join(tmp, "live-config"), {});
    ok(!memBinds.includes(liveAgyHome) && memoryRwBindDirs("agy", path.join(tmp, "live-data"), path.join(tmp, "live-config")).includes(liveAgyHome), "sandbox rw-binds agy account home, bins stay read-only");
    ok(memoryRwBindDirs("claude", path.join(tmp, "live-data"), path.join(tmp, "live-config")).includes(liveClaudeHome), "sandbox rw-binds claude account home");
    const credFile = path.join(liveClaudeHome, ".credentials.json");
    const fp1 = credFingerprint([credFile])[0];
    ok(fp1 !== "absent" && credFingerprint([credFile])[0] === fp1, "credential fingerprint stable");
    fs.writeFileSync(credFile, "{\"token\":2}");
    ok(credFingerprint([credFile])[0] !== fp1, "credential fingerprint detects change");
    ok(mcpMatchersOf(JSON.stringify({ mcpServers: { a: { command: "npx", enabled: false }, b: { command: "node", gated: true }, c: { command: "npx" } } })).map((m) => m.name).join(",") === "c", "mcp matchers exclude disabled and gated");
    ok(!isExternalCmdline("node /usr/bin/serve.js", { name: "absent-name", command: "node" }), "generic command without name token is not external");
    ok(isExternalCmdline("npx -y some-mcp-server", { name: "some-mcp-server", command: "npx" }), "name token match is external");
    const feDir = path.join(tmp, "fe-events");
    fs.mkdirSync(feDir, { recursive: true });
    fs.writeFileSync(path.join(feDir, "000000.jsonl"), [JSON.stringify({ seq: 1, kind: "prompt", at: 1000 }), JSON.stringify({ seq: 2, kind: "error", at: 1010 }), JSON.stringify({ seq: 3, kind: "status", at: 1020 }), JSON.stringify({ seq: 4, kind: "usage", at: 1250 })].join("\n") + "\n");
    ok(firstHarnessEventAt(feDir) === 1250, "first harness event skips prompt, status and error");
    ok(mcpBindDirs(JSON.stringify({ mcpServers: { s: { command: "/opt/mcp-servers/srv/run.js", args: ["/data/jobs/job1/input.json", "--flag"] } } })).join(",") === "/data/jobs/job1,/opt/mcp-servers/srv", "mcp bind dirs from command and args paths");
    const pkgSrc = path.join(tmp, "mcp-pkg", "src");
    fs.mkdirSync(path.join(pkgSrc, "src"), { recursive: true });
    fs.mkdirSync(path.join(pkgSrc, "node_modules"), { recursive: true });
    fs.writeFileSync(path.join(pkgSrc, "src", "server.js"), "");
    const venvDir = path.join(tmp, "mcp-venv");
    fs.mkdirSync(path.join(venvDir, "bin"), { recursive: true });
    fs.writeFileSync(path.join(venvDir, "bin", "python"), "");
    fs.writeFileSync(path.join(venvDir, "pyvenv.cfg"), "");
    ok(mcpBindDirs(JSON.stringify({ mcpServers: { e: { command: path.join(venvDir, "bin", "python") }, p: { command: path.join(pkgSrc, "src", "server.js") } } })).join(",") === pkgSrc + "," + venvDir, "mcp bind dirs climb to venv and node package roots");
    ok(JSON.parse(stripFigcraft("{\"mcpServers\":{}}")).mcpServers.figcraft.enabled === false, "figcraft disabled entry inserted when absent");
    const memInfoGood = path.join(tmp, "meminfo-good");
    fs.writeFileSync(memInfoGood, "MemAvailable:  8388608 kB\n");
    const memInfoLow = path.join(tmp, "meminfo-low");
    fs.writeFileSync(memInfoLow, "MemAvailable:    1024 kB\n");
    let memStopped = false;
    try { await memoryRun({ ...opts, mcp: false, memoryCounts: [1], memoryRepeats: 1, meminfoPath: memInfoLow }); } catch (e) { memStopped = /memory stop at 0 Sessions/.test(String(e)); }
    ok(memStopped, "memory stop refuses below floor at 0 Sessions");
    fs.writeFileSync(path.join(liveConfig, "mcp.json"), JSON.stringify({ mcpServers: { figcraft: { command: "figcraft-cmd" }, keep: { command: "keep-cmd" } } }));
    const memTable = await memoryRun({ ...opts, mcp: true, memoryCounts: [1, 2], memoryRepeats: 2, meminfoPath: memInfoGood });
    ok(memTable.includes("sessions") && memTable.includes("per added Session"), "memory table prints counts and slope");
    ok(!fs.existsSync(path.join(opts.benchRoot, "runs", "memory", "repeat-1", "config")), "memory config gone after run");
    ok(fs.readFileSync(path.join(liveConfig, "mcp.json"), "utf8").includes("figcraft"), "live mcp.json untouched");
    const memCli = spawnSync("bun", [path.join(path.dirname(process.argv[1]), "bench.ts"), "memory", "--harness", "bogus"], { encoding: "utf8", timeout: 30_000 });
    ok(memCli.status !== 0 && (memCli.stderr + memCli.stdout).includes("unknown --harness"), "memory --harness bogus refused");
    ok(!fs.existsSync(path.join(opts.benchRoot, "runs", "retry-exp", "fx-A1-r1", "config")), "config gone after retry success");
    let refused = false;
    try {
      const exp2: Experiment = { name: "vary-exp", tasksRoot, arms: defaultArms(), armNames: ["A1", "B"], repeats: 1 };
      await runExperiment(exp2, { ...opts, stubEnv: { WICK_BENCH_STUB_VARY: "1" } });
    } catch (e) { refused = /prompt hashes/.test(String(e)); }
    ok(refused, "prompt-hash guard stops experiment when system differs");
    let badKeyThrew = false;
    try { await runExperiment({ name: "badkey-exp", tasksRoot, arms: { A1: { settings: {}, prompts: { policy: "x\n" } }, B: { settings: {}, prompts: {} } }, armNames: ["A1", "B"], repeats: 1 }, opts); } catch (e) { badKeyThrew = /outside overlay/.test(String(e)); }
    ok(badKeyThrew, "arm prompts key outside overlay ids refused");
    ok(stopAfterRepeat1([...mkRows("A1", [[8, 1, 1]]), ...mkRows("A2", [[5, 1, 1]])], ["A1", "A2"]) !== null, "stop point arm passes all");
    ok(stopAfterRepeat1([...mkRows("A1", [[4, 1, 1]]), ...mkRows("A2", [[5, 1, 1]])], ["A1", "A2"]) === null, "stop point mixed pass continues");
    ok(stopAfterRepeat1([...mkRows("A1", [[0, 1, 1]]), ...mkRows("A2", [[0, 1, 1]])], ["A1", "A2"]) !== null, "stop point all fail stops");
    const longRows = (nudge: boolean): Row[] => mkRows("A1", [[5, 1, 1]]).map((r, i) => i === 0 ? { ...r, task: "long1", nudgeSeen: nudge } : r);
    ok(stopAfterRepeat1(longRows(false), ["A1"], ["long1"]) !== null, "stop long task no nudge");
    ok(stopAfterRepeat1(longRows(true), ["A1"], ["long1"]) === null, "stop long task nudged continues");
    ok(stopAfterRepeat1(longRows(false), ["A1"], ["long1"], true) === null, "waived long nudge stop continues");
    ok(stopAfterRepeat1([...mkRows("A1", [[8, 1, 1]]), ...mkRows("A2", [[5, 1, 1]])], ["A1", "A2"], [], false, true) === null, "waived all-or-none stop continues");
    const selfPath = path.resolve(process.argv[1]);
    const cliBench = path.join(tmp, "bench-cli");
    const hbDir = path.join(cliBench, "held-back", "hb-a");
    fs.mkdirSync(path.join(hbDir, "fx"), { recursive: true });
    fs.writeFileSync(path.join(hbDir, "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(hbDir, "task.json"), JSON.stringify({ fixture: "fx", prompt: "change base to done", minutes: 1 }));
    fs.writeFileSync(path.join(hbDir, "check.sh"), "grep -qx done fx/file.txt\n");
    const hbBDir = path.join(cliBench, "held-back", "hb-b");
    fs.mkdirSync(path.join(hbBDir, "fx"), { recursive: true });
    fs.writeFileSync(path.join(hbBDir, "fx", "file.txt"), "base\n");
    fs.writeFileSync(path.join(hbBDir, "task.json"), JSON.stringify({ fixture: "fx", prompt: "change base to done", minutes: 1 }));
    fs.writeFileSync(path.join(hbBDir, "check.sh"), "grep -qx done fx/file.txt\n");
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
    "function hashes() { if (process.env.WICK_BENCH_STUB_NOHASH === \"1\") return {}; const h = { policy: \"h-policy\", system: \"h-system\" }; for (const id of [\"model.muse-ember\", \"nudge.model.muse-ember\"]) { const f = path.join(configRoot, \"prompts\", id + \".md\"); const text = fs.existsSync(f) ? fs.readFileSync(f, \"utf8\") : \"\"; h[id] = text.trim() ? \"ov:\" + text.trim() : \"default:\" + id; if (process.env.WICK_BENCH_STUB_VARY === \"1\" && text.trim()) h.system = \"h-system-b\"; } return h; }",
    "Bun.serve({ port: port || 0, hostname: \"127.0.0.1\", async fetch(req) {",
    "  const url = new URL(req.url);",
    "  if (req.method === \"GET\" && url.pathname === \"/api/projects\") return Response.json([]);",
    "  if (req.method === \"POST\" && url.pathname === \"/api/projects\") { const body = await req.json(); const id = \"prj_\" + ++seq; projects.set(id, body); return Response.json({ id, name: body.name, root: body.root }, { status: 201 }); }",
    "  if (req.method === \"POST\" && url.pathname === \"/api/sessions\") { const body = await req.json(); const id = \"ses_\" + ++seq; sessions.set(id, { projectId: body.projectId, model: body.model || \"stub/model\" }); return Response.json({ id, title: body.title || \"\", model: body.model || \"stub/model\" }, { status: 201 }); }",
    "  const m = url.pathname.match(/^\\/api\\/sessions\\/([^/]+)\\/prompt$/);",
    "  if (req.method === \"POST\" && url.pathname.includes(\"/api/sessions/\") && url.pathname.endsWith(\"/prompt\") && process.env.WICK_BENCH_STUB_DIE_AFTER_USAGE_ONCE === \"1\") { const uf = path.join(path.dirname(dataRoot), \"stub-usage-count\"); if (!fs.existsSync(uf)) { fs.writeFileSync(uf, \"1\"); const dir0 = path.join(dataRoot, \"sessions\", \"ses_attempt1\", \"events\"); fs.mkdirSync(dir0, { recursive: true }); const u0 = { inputTokens: 150, cachedTokens: 40, cacheCreationTokens: 10, outputTokens: 25, durationMs: 1234 }; fs.writeFileSync(path.join(dir0, \"000000.jsonl\"), JSON.stringify({ v: 1, seq: ++seq, sessionId: \"ses_attempt1\", kind: \"usage\", at: Date.now(), data: u0 }) + String.fromCharCode(10)); process.exit(3); } }",
    "  if (req.method === \"POST\" && m) { const id = m[1]; const s = sessions.get(id); if (process.env.WICK_BENCH_STUB_HANG === \"1\") { fs.appendFileSync(path.join(path.dirname(dataRoot), \"stub-prompts.log\"), id + \"\\n\"); return Response.json({}, { status: 202 }); } const dir = path.join(dataRoot, \"sessions\", id, \"events\"); fs.mkdirSync(dir, { recursive: true }); const usage = { inputTokens: 150, cachedTokens: 40, cacheCreationTokens: 10, outputTokens: 25, durationMs: 1234, breakdown: { system: 10, toolDefinitions: 5, toolCalls: 0, toolResults: 120, compression: 10, conversation: 5, images: 0, imageCount: 0, estimatedTokens: 150 } }; const ev = (kind, data) => JSON.stringify({ v: 1, seq: ++seq, sessionId: id, kind, at: Date.now(), data }); const first = ev(\"prompt\", { text: \"x\" }) + \"\\n\" + ev(\"status\", { state: \"working\" }) + \"\\n\" + ev(\"usage\", usage) + \"\\n\"; const rest = process.env.WICK_BENCH_STUB_NOANSWER === \"1\" ? ev(\"status\", { state: \"idle\" }) + \"\\n\" : ev(\"assistant_chunk\", { text: \"done\" }) + \"\\n\" + ev(\"status\", { state: \"idle\" }) + \"\\n\"; if (process.env.WICK_BENCH_STUB_SLOW === \"1\") { fs.writeFileSync(path.join(dir, \"000000.jsonl\"), first); setTimeout(() => fs.appendFileSync(path.join(dir, \"000000.jsonl\"), rest), 250); } else fs.writeFileSync(path.join(dir, \"000000.jsonl\"), first + rest); fs.writeFileSync(path.join(dataRoot, \"sessions\", id, \"meta.json\"), JSON.stringify({ id, model: (s && s.model) || \"stub/model\", promptHashes: hashes() })); const root = (projects.get(s && s.projectId) || {}).root; if (root) fs.writeFileSync(path.join(root, \"file.txt\"), \"fixed\\n\"); fs.appendFileSync(path.join(path.dirname(dataRoot), \"stub-prompts.log\"), id + \"\\n\"); return Response.json({}, { status: 202 }); }",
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
    if (PROJECT_PATH_IDS.includes(k) && k in a && k in b) continue;
    if (a[k] !== b[k]) return false;
  }
  return true;
}

function costOf(t: { fresh: number; cached: number; cacheCreation: number; output: number }, price: Price | null): number | null {
  if (!price) return null;
  return (t.fresh * price.inputPerM + t.cached * price.cacheReadPerM + t.cacheCreation * price.cacheWritePerM + t.output * price.outputPerM) / 1_000_000;
}

function stopAfterRepeat1(rows: Row[], baselineArms: string[], longTasks: string[] = [], waiveLongNudgeStop: boolean = false, waiveAllOrNoneStop: boolean = false): string | null {
  for (const arm of waiveAllOrNoneStop ? [] : baselineArms) {
    const first = rows.filter((r) => r.arm === arm && r.repeat === 1);
    if (first.length === 0) continue;
    if (first.every((r) => r.success)) return "stop: arm " + arm + " passed all tasks in repeat 1";
    if (first.every((r) => !r.success)) return "stop: arm " + arm + " passed no tasks in repeat 1";
  }
  if (longTasks.length > 0) {
    const longRows = rows.filter((r) => r.repeat === 1 && longTasks.includes(r.task));
    if (longRows.length > 0 && longRows.every((r) => !r.nudgeSeen) && !waiveLongNudgeStop) return "stop: long task triggered no nudge in repeat 1";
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

function bwrapArgs(runDir: string, workDir: string, extra: { taskDir?: string; liveData?: string; binPath?: string; stubEnv?: Record<string, string>; bindDirs?: string[]; rwBindDirs?: string[] }): string[] {
  const home = os.homedir();
  const bunDir = path.join(home, ".bun");
  const skillsDir = path.join(home, ".agents", "skills");
  const piDir = extra.liveData ? discoverPiDir(extra.liveData) : null;
  const args: string[] = ["bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/root", "--tmpfs", "/tmp", "--tmpfs", "/home"];
  if (fs.existsSync("/opt/emberloop-rs")) args.push("--tmpfs", "/opt/emberloop-rs");
  args.push("--ro-bind", bunDir, bunDir, "--ro-bind", skillsDir, skillsDir);
  if (piDir) args.push("--ro-bind", piDir, piDir);
  if (extra.bindDirs) for (const d of extra.bindDirs) args.push("--ro-bind", d, d);
  if (extra.rwBindDirs) for (const d of extra.rwBindDirs) args.push("--bind", d, d);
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

function firstHarnessEventAt(eventsDir: string): number | null {
  if (!fs.existsSync(eventsDir)) return null;
  let bestSeq = Number.POSITIVE_INFINITY;
  let bestAt: number | null = null;
  for (const f of fs.readdirSync(eventsDir).sort()) {
    if (!f.endsWith(".jsonl")) continue;
    for (const line of fs.readFileSync(path.join(eventsDir, f), "utf8").split("\n")) {
      if (!line.trim()) continue;
      let ev: { seq?: number; kind?: string; at?: number };
      try { ev = JSON.parse(line); } catch { continue; }
      if (ev.kind === "prompt" || ev.kind === "status" || ev.kind === "error") continue;
      const at = Number(ev.at ?? 0);
      const seq = Number(ev.seq ?? 0);
      if (at && seq < bestSeq) { bestSeq = seq; bestAt = at; }
    }
  }
  return bestAt;
}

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
        if (ev.kind === "compression" && ev.sessionId === mainId && data.action === "nudge") totals.nudgeSeen = true;
        if (ev.kind === "assistant_chunk" && ev.sessionId === mainId && typeof data.text === "string") chunks.push({ seq: Number(ev.seq ?? 0), text: data.text });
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

function latestMainStatus(dataRoot: string, mainId: string, afterAt: number): string | null {
  const evDir = path.join(dataRoot, "sessions", mainId, "events");
  if (!fs.existsSync(evDir)) return null;
  let bestSeq = -1;
  let state: string | null = null;
  for (const file of fs.readdirSync(evDir).sort()) {
    if (!file.endsWith(".jsonl")) continue;
    for (const line of fs.readFileSync(path.join(evDir, file), "utf8").split("\n")) {
      if (!line.trim()) continue;
      let ev: { seq?: number; sessionId?: string; kind?: string; at?: number; data?: Record<string, unknown> };
      try { ev = JSON.parse(line); } catch { continue; }
      if (ev.kind !== "status" || ev.sessionId !== mainId) continue;
      if (Number(ev.at ?? 0) < afterAt) continue;
      const seq = Number(ev.seq ?? 0);
      if (seq > bestSeq) { bestSeq = seq; state = typeof ev.data?.state === "string" ? ev.data.state : null; }
    }
  }
  return state;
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

interface ProcRec { pid: number; ppid: number; cmdline: string; pssKb: number }

function median(nums: number[]): number {
  const s = [...nums].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

function memAvailableKb(meminfo: string): number {
  const m = meminfo.match(/^MemAvailable:\s+(\d+) kB/m);
  return m ? Number(m[1]) : Number.POSITIVE_INFINITY;
}

function stripFigcraft(jsonText: string): string {
  const d = JSON.parse(jsonText);
  if (d && typeof d === "object" && d.mcpServers && typeof d.mcpServers === "object") {
    if (!d.mcpServers.figcraft || typeof d.mcpServers.figcraft !== "object") d.mcpServers.figcraft = { enabled: false };
    else d.mcpServers.figcraft.enabled = false;
  }
  return JSON.stringify(d);
}

interface McpMatcher { name: string; command: string }

function mcpMatchersOf(mcpText: string): McpMatcher[] {
  const servers = (JSON.parse(mcpText).mcpServers ?? {}) as Record<string, { command?: unknown; enabled?: unknown; gated?: unknown }>;
  const out: McpMatcher[] = [];
  for (const [name, s] of Object.entries(servers)) {
    if (!s || s.enabled === false || s.gated === true) continue;
    if (typeof s.command === "string" && s.command) out.push({ name, command: s.command });
  }
  return out;
}

const GENERIC_CMDS = new Set(["node", "bun", "deno", "python", "python3", "npx", "uvx", "docker", "sh", "bash"]);

function isExternalCmdline(cmdline: string, m: McpMatcher): boolean {
  const tokens = cmdline.split(/\s+/).filter(Boolean);
  if (tokens.includes(m.name)) return true;
  const base = (m.command.split("/").pop() ?? m.command).toLowerCase();
  if (GENERIC_CMDS.has(base)) return false;
  return tokens.some((t) => t === m.command || t.endsWith("/" + base) || (t.split("/").pop() ?? t).toLowerCase() === base);
}

function mcpBindDirs(mcpText: string): string[] {
  const servers = (JSON.parse(mcpText).mcpServers ?? {}) as Record<string, { command?: unknown; args?: unknown; enabled?: unknown; gated?: unknown }>;
  const dirs = new Set<string>();
  const hasMarker = (d: string) => fs.existsSync(path.join(d, "pyvenv.cfg")) || fs.existsSync(path.join(d, "node_modules")) || fs.existsSync(path.join(d, "package.json"));
  for (const s of Object.values(servers)) {
    if (!s || s.enabled === false || s.gated === true) continue;
    const paths = [typeof s.command === "string" ? s.command : "", ...(Array.isArray(s.args) ? s.args.filter((a): a is string => typeof a === "string") : [])];
    for (const p of paths) {
      if (!p.startsWith("/")) continue;
      let dir = p;
      try { if (!fs.statSync(p).isDirectory()) dir = path.dirname(p); } catch { dir = path.dirname(p); }
      if (dir === "/") continue;
      let bind = dir;
      let cur = path.dirname(dir);
      for (let i = 0; i < 8; i++) {
        if (hasMarker(cur)) { bind = cur; break; }
        const parent = path.dirname(cur);
        if (parent === cur || parent === "/") break;
        cur = parent;
      }
      dirs.add(bind);
    }
  }
  return [...dirs].sort();
}

function descendantsOf(rootPid: number, recs: ProcRec[]): ProcRec[] {
  const children = new Map<number, ProcRec[]>();
  for (const r of recs) {
    const arr = children.get(r.ppid) ?? [];
    arr.push(r);
    children.set(r.ppid, arr);
  }
  const out: ProcRec[] = [];
  const seen = new Set<number>();
  const queue = recs.filter((r) => r.pid === rootPid);
  while (queue.length) {
    const cur = queue.shift()!;
    if (seen.has(cur.pid)) continue;
    seen.add(cur.pid);
    out.push(cur);
    for (const c of children.get(cur.pid) ?? []) queue.push(c);
  }
  return out;
}

function classifyProc(pid: number, cmdline: string, rootPid: number, matchers: McpMatcher[]): string {
  if (pid === rootPid) return "daemon";
  const base = cmdline.split(/\s+/)[0] ?? "";
  if (cmdline.includes("agy_acp_server") || cmdline.includes("localharness_external")) return "harness";
  if (base === "pi" || base.endsWith("/pi") || base === "claude" || base.endsWith("/claude")) return "harness";
  if (cmdline.includes("wick") && /\bmcp\b/.test(cmdline)) return "wick mcp";
  if (matchers.some((m) => isExternalCmdline(cmdline, m))) return "external";
  if (/(^|\s|\/)python[0-9.]*(\s|$)/.test(cmdline)) return "python";
  if (cmdline.includes("--data-root")) return "daemon";
  return "other";
}

function groupPss(recs: ProcRec[], rootPid: number, matchers: McpMatcher[]): Record<string, number> {
  const groups: Record<string, number> = { daemon: 0, harness: 0, "wick mcp": 0, python: 0, external: 0, other: 0 };
  const byPid = new Map(recs.map((r) => [r.pid, r]));
  const own = new Map(recs.map((r) => [r.pid, classifyProc(r.pid, r.cmdline, rootPid, matchers)]));
  for (const r of recs) {
    let g = own.get(r.pid)!;
    if (g === "other") {
      let p = r.ppid;
      const seen = new Set<number>();
      while (p && !seen.has(p)) {
        seen.add(p);
        if (own.get(p) === "external") { g = "external"; break; }
        p = byPid.get(p)?.ppid ?? 0;
      }
    }
    groups[g] += r.pssKb;
  }
  return groups;
}

function readPssKb(pid: number): number {
  try {
    const m = fs.readFileSync("/proc/" + pid + "/smaps_rollup", "utf8").match(/^Pss:\s+(\d+) kB/m);
    return m ? Number(m[1]) : 0;
  } catch { return 0; }
}

function scanProcs(): ProcRec[] {
  const out: ProcRec[] = [];
  for (const name of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(name)) continue;
    const pid = Number(name);
    try {
      const stat = fs.readFileSync("/proc/" + pid + "/stat", "utf8");
      const close = stat.lastIndexOf(")");
      const rest = stat.slice(close + 2).split(/\s+/);
      const cmdline = fs.readFileSync("/proc/" + pid + "/cmdline", "utf8").replace(/\0/g, " ").trim();
      out.push({ pid, ppid: Number(rest[1]), cmdline, pssKb: 0 });
    } catch { continue; }
  }
  return out;
}

function snapshotPss(rootPid: number, matchers: McpMatcher[]): Record<string, number> {
  const desc = descendantsOf(rootPid, scanProcs());
  return groupPss(desc.map((r) => ({ ...r, pssKb: readPssKb(r.pid) })), rootPid, matchers);
}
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
  const piDevRun = path.join(opts.liveData, "models", "pi-dev.json");
  if (fs.existsSync(piDevRun)) fs.copyFileSync(piDevRun, path.join(dataRoot, "models", "pi-dev.json"));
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
    const promptAt = Date.now();
    await postJson(port, "/api/sessions/" + mainId + "/prompt?async=true", { text: task.prompt });
    const deadline = started + task.minutes * 60_000;
    const pollMs = Math.max(50, Math.min(250, Math.floor(opts.idleMs / 4)));
    const settleMs = Math.min(2_000, opts.idleMs);
    let idleSince = 0;
    for (;;) {
      await sleep(pollMs);
      if (child.exitCode !== null) { endReason = "error"; break; }
      const totals = readEvents(dataRoot, mainId);
      if (totals.inputTotal > TOKEN_CAP) { endReason = "limit"; break; }
      if (Date.now() >= deadline) { endReason = "limit"; break; }
      if (latestMainStatus(dataRoot, mainId, promptAt) === "idle") {
        if (!idleSince) idleSince = Date.now();
        else if (Date.now() - idleSince >= settleMs) { endReason = "idle"; break; }
      } else idleSince = 0;
    }
  } catch {
    endReason = "error";
  } finally {
    killProc(child); if (activeChild === child) activeChild = null;
  }
  wallMs = Math.max(0, Date.now() - started);
  const totals = readEvents(dataRoot, mainId);
  let promptHashes: Record<string, string> = {};
  try {
    const meta = JSON.parse(fs.readFileSync(path.join(dataRoot, "sessions", mainId, "meta.json"), "utf8")) as { promptHashes?: Record<string, string> };
    promptHashes = meta.promptHashes ?? {};
  } catch { }
  if (endReason === "idle" && OVERLAY_IDS.some((id) => !promptHashes[id])) endReason = "error";
  if (endReason === "idle" && fs.existsSync(path.join(task.dir, "reference.txt")) && !totals.answerText.trim()) endReason = "error";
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
  for (const [armName, def] of Object.entries(exp.arms)) {
    for (const id of Object.keys(def.prompts ?? {})) {
      if (!OVERLAY_IDS.includes(id)) throw new Error("arm " + armName + " prompts key outside overlay ids: " + id);
    }
  }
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
      throw new Error("prompt hashes differ beyond overlay/project-path ids " + [...OVERLAY_IDS, ...PROJECT_PATH_IDS].join(",") + ": baseline " + JSON.stringify(baseRep.promptHashes) + " vs B " + JSON.stringify(bRep.promptHashes));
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
      const reason = stopAfterRepeat1(rows, baselineArms, longTasks, exp.waiveLongNudgeStop === true, exp.waiveAllOrNoneStop === true);
      if (reason) {
        fs.writeFileSync(path.join(expDir, "stop.txt"), reason + "\n");
        console.log(reason);
        stopped = true;
      }
    }
  }
  return rows;
}
const MEMORY_MODELS: Record<string, string> = { pi: "opencode-go/hy4-flash", claude: "claude/claude-haiku-4-5-20251001", agy: "gemini-4-neon" };
function modelForHarness(harness: string): string {
  const model = MEMORY_MODELS[harness];
  if (!model) throw new Error("unknown --harness " + harness + " (want pi|claude|agy)");
  return model;
}
function latestVersionBin(root: string, file: string): string | null {
  try {
    const versions = fs.readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory() && fs.existsSync(path.join(root, d.name, file))).map((d) => d.name).sort();
    const last = versions[versions.length - 1];
    return last ? path.join(root, last, file) : null;
  } catch { return null; }
}
function binEnvFor(liveData: string): Record<string, string> {
  const env: Record<string, string> = {};
  const piDir = discoverPiDir(liveData);
  if (piDir) env.WICK_PI_BIN = path.join(piDir, "pi");
  const agyBin = latestVersionBin(path.join(liveData, "agy-acp"), "agy_acp_server.par");
  if (agyBin) env.WICK_AGY_BIN = agyBin;
  const claudeBin = latestVersionBin(path.join(liveData, "claude"), "claude") ?? path.join(os.homedir(), ".bun", "bin", "claude");
  if (fs.existsSync(claudeBin)) env.WICK_CLAUDE_BIN = claudeBin;
  return env;
}
function memoryBindDirs(harness: string, liveData: string, liveConfig: string, binEnv: Record<string, string>): string[] {
  const dirs: string[] = [];
  for (const k of ["WICK_AGY_BIN", "WICK_CLAUDE_BIN"]) { const b = binEnv[k]; if (b) dirs.push(path.dirname(b)); }
  return dirs.filter((d) => fs.existsSync(d));
}
function memoryRwBindDirs(harness: string, liveData: string, liveConfig: string): string[] {
  const dirs: string[] = [];
  if (harness === "claude") dirs.push(path.join(liveData, "claude-homes", "default"));
  if (harness === "agy") dirs.push(path.join(liveConfig, "accounts", "agy", "default"));
  return dirs.filter((d) => fs.existsSync(d));
}
function linkAccountHomes(harness: string, dataRoot: string, configRoot: string, liveData: string, liveConfig: string): void {
  const link = (target: string, linkPath: string) => {
    if (!fs.existsSync(target)) throw new Error("no live " + harness + " account at " + target + "; sign in live first (logins are linked, never copied)");
    fs.mkdirSync(path.dirname(linkPath), { recursive: true });
    fs.symlinkSync(target, linkPath, "dir");
  };
  if (harness === "claude") link(path.join(liveData, "claude-homes", "default"), path.join(dataRoot, "claude-homes", "default"));
  if (harness === "agy") link(path.join(liveConfig, "accounts", "agy", "default"), path.join(configRoot, "accounts", "agy", "default"));
}
function credentialFiles(harness: string, liveData: string, liveConfig: string): string[] {
  if (harness === "claude") return [path.join(liveData, "claude-homes", "default", ".credentials.json"), path.join(liveData, "claude-homes", "default", "oauth-token")];
  if (harness === "agy") return [path.join(liveConfig, "accounts", "agy", "default", "antigravity-acp", "acp_token.json")];
  return [path.join(liveConfig, "keys.json")];
}
function credFingerprint(files: string[]): string[] {
  return files.map((f) => {
    try {
      const st = fs.statSync(f);
      return createHash("sha256").update(fs.readFileSync(f)).digest("hex").slice(0, 12) + "@" + Math.round(st.mtimeMs);
    } catch { return "absent"; }
  });
}

async function memoryRun(opts: MemoryOpts): Promise<string> {
  const counts = opts.memoryCounts ?? [1, 3, 5];
  const repeats = opts.memoryRepeats ?? 3;
  const harnessName = opts.harness ?? "pi";
  const model = modelForHarness(harnessName);
  const credFiles = credentialFiles(harnessName, opts.liveData, opts.liveConfig);
  const credBefore = credFingerprint(credFiles);
  const binEnv = { ...binEnvFor(opts.liveData), ...(opts.stubEnv ?? {}) };
  const memPath = opts.meminfoPath ?? "/proc/meminfo";
  const checkFloor = (n: number) => {
    const kb = memAvailableKb(fs.readFileSync(memPath, "utf8"));
    if (kb < MEM_FLOOR_KB) throw new Error("memory stop at " + n + " Sessions: MemAvailable " + kb + " kB below 1.5GB floor");
  };
  checkFloor(0);
  const byCount = new Map<number, { groups: Record<string, number>[]; first: number[] }>();
  let failure: unknown = null;
  try {
  let matchers: McpMatcher[] = [];
  let bindDirs: string[] = [];
  let mcpText = JSON.stringify({ mcpServers: {} });
  if (opts.mcp) {
    mcpText = stripFigcraft(fs.readFileSync(path.join(opts.liveConfig, "mcp.json"), "utf8"));
    matchers = mcpMatchersOf(mcpText);
    bindDirs = mcpBindDirs(mcpText).filter((d) => fs.existsSync(d));
  }
  for (let r = 1; r <= repeats; r++) {
    const runDir = path.join(opts.benchRoot, "runs", "memory", "repeat-" + r);
    const dataRoot = path.join(runDir, "data");
    const configRoot = path.join(runDir, "config");
    const workDir = path.join(runDir, "work");
    for (const d of [dataRoot, configRoot, workDir]) fs.rmSync(d, { recursive: true, force: true });
    fs.mkdirSync(path.join(runDir, "home"), { recursive: true });
    fs.mkdirSync(path.join(dataRoot, "models"), { recursive: true });
    fs.mkdirSync(path.join(configRoot, "prompts"), { recursive: true });
    fs.mkdirSync(workDir, { recursive: true });
    fs.writeFileSync(path.join(workDir, "README.txt"), "memory bench\n");
    const settings = JSON.parse(fs.readFileSync(path.join(opts.liveData, "settings.json"), "utf8")) as Record<string, unknown>;
    fs.writeFileSync(path.join(dataRoot, "settings.json"), JSON.stringify(settings));
    fs.copyFileSync(path.join(opts.liveData, "models", "catalogue.json"), path.join(dataRoot, "models", "catalogue.json"));
    const piDevMem = path.join(opts.liveData, "models", "pi-dev.json");
    if (fs.existsSync(piDevMem)) fs.copyFileSync(piDevMem, path.join(dataRoot, "models", "pi-dev.json"));
    fs.copyFileSync(findKeys(opts.liveConfig), path.join(configRoot, "keys.json"));
    fs.chmodSync(path.join(configRoot, "keys.json"), 0o600);
    fs.writeFileSync(path.join(configRoot, "mcp.json"), mcpText);
    const pluginFile = path.join(opts.liveConfig, "plugins.json");
    let plugins: { version?: number; disabled?: string[] } = { version: 1, disabled: [] };
    if (fs.existsSync(pluginFile)) { try { plugins = JSON.parse(fs.readFileSync(pluginFile, "utf8")); } catch { plugins = { version: 1, disabled: [] }; } }
    plugins.version = 1;
    plugins.disabled = [...new Set([...(Array.isArray(plugins.disabled) ? plugins.disabled : []), "plugin.craft"])];
    fs.writeFileSync(path.join(configRoot, "plugins.json"), JSON.stringify(plugins));
    fs.mkdirSync(path.join(runDir, "bin"), { recursive: true });
    linkAccountHomes(harnessName, dataRoot, configRoot, opts.liveData, opts.liveConfig);
    const port = await freePort();
    const daemonArgs = ["--data-root", dataRoot, "--config-root", configRoot, "--port", String(port), "--host", "127.0.0.1"];
    let child: ReturnType<typeof spawn>;
    if (opts.sandbox) {
      const argv = [...bwrapArgs(runDir, workDir, { liveData: opts.liveData, binPath: opts.bin, stubEnv: binEnv, bindDirs: [...bindDirs, ...memoryBindDirs(harnessName, opts.liveData, opts.liveConfig, binEnv)], rwBindDirs: memoryRwBindDirs(harnessName, opts.liveData, opts.liveConfig) }).slice(1), path.join(runDir, "bin", "wick"), ...daemonArgs];
      child = spawn("bwrap", argv, { detached: true, stdio: "ignore" });
    } else {
      child = spawn(opts.bin, daemonArgs, { detached: true, stdio: "ignore", env: { ...process.env, ...binEnv } });
    }
    activeConfig = configRoot;
    activeChild = child;
    try {
      await waitHealth(port, child, 60_000);
      const proj = await postJson(port, "/api/projects", { name: "memory-r" + r, root: workDir });
      const projectId = String(proj.json.id ?? "");
      if (!projectId) throw new Error("create project returned no id");
      let created = 0;
      for (const count of counts) {
        checkFloor(count);
        const firsts: number[] = [];
        while (created < count) {
          const ses = await postJson(port, "/api/sessions", { projectId, title: "memory", model });
          const sesId = String(ses.json.id ?? "");
          if (!sesId) throw new Error("create session returned no id");
          const sentAt = Date.now();
          await postJson(port, "/api/sessions/" + sesId + "/prompt?async=true", { text: "Reply with one word." });
          const evDir = path.join(dataRoot, "sessions", sesId, "events");
          let firstAt = firstHarnessEventAt(evDir);
          while (firstAt === null) {
            await sleep(25);
            firstAt = firstHarnessEventAt(evDir);
            if (Date.now() - sentAt > 600_000) throw new Error("no harness event within 600s for session " + sesId);
          }
          firsts.push(firstAt - sentAt);
          created++;
        }
        const deadline = Date.now() + 600_000;
        const pollMs = Math.max(50, Math.min(250, Math.floor(opts.idleMs / 4)));
        let lastMtime = 0;
        let quietSince = Date.now();
        for (;;) {
          await sleep(pollMs);
          if (child.exitCode !== null) throw new Error("daemon exited during memory run repeat " + r);
          const mtime = latestEventMtime(dataRoot);
          if (mtime !== lastMtime) { lastMtime = mtime; quietSince = Date.now(); }
          if (lastMtime > 0 && Date.now() - quietSince >= opts.idleMs) break;
          if (Date.now() >= deadline) throw new Error("memory idle deadline exceeded at " + count + " Sessions");
        }
        const groups = snapshotPss(child.pid, matchers);
        const entry = byCount.get(count) ?? { groups: [], first: [] };
        entry.groups.push(groups);
        entry.first.push(...firsts);
        byCount.set(count, entry);
      }
    } finally {
      killProc(child); if (activeChild === child) activeChild = null;
      activeConfig = null;
      fs.rmSync(configRoot, { recursive: true, force: true });
      if (harnessName === "claude") {
        const homes = path.join(dataRoot, "claude-homes");
        if (fs.existsSync(homes)) for (const e of fs.readdirSync(homes)) if (e !== "default") fs.rmSync(path.join(homes, e), { recursive: true, force: true });
      }
    }
  }
  } catch (e) { failure = e; }
  const credAfter = credFingerprint(credFiles);
  const credLines = credFiles.map((f, i) => "credential " + path.basename(f) + ": " + (credBefore[i] === credAfter[i] ? "unchanged" : "CHANGED " + credBefore[i] + " -> " + credAfter[i]));
  if (failure) { console.error(credLines.join("\n")); throw failure; }
  const mb = (kb: number) => (kb / 1024).toFixed(1);
  const lines = ["sessions\tdaemon\tharness\twick mcp\tpython\texternal\tother\ttotal\tfirst-event-ms"];
  const totals = new Map<number, number>();
  for (const count of counts) {
    const entry = byCount.get(count)!;
    const med = (g: string) => median(entry.groups.map((x) => x[g]));
    const total = median(entry.groups.map((x) => Object.values(x).reduce((a, b) => a + b, 0)));
    totals.set(count, total);
    lines.push([count, mb(med("daemon")), mb(med("harness")), mb(med("wick mcp")), mb(med("python")), mb(med("external")), mb(med("other")), mb(total), Math.round(median(entry.first))].join("\t"));
  }
  const lo = counts[0];
  const hi = counts[counts.length - 1];
  if (hi > lo) lines.push("per added Session: " + mb((totals.get(hi)! - totals.get(lo)!) / (hi - lo)) + " MB (total slope " + lo + "->" + hi + ")");
  return credLines.join("\n") + "\n" + lines.join("\n");
}
function flagValue(args: string[], name: string): string | undefined {
  const i = args.indexOf(name);
  return i >= 0 && i + 1 < args.length ? args[i + 1] : undefined;
}

function benchRunOpts(benchRoot: string, bwrapOk: boolean): RunOpts {
  return {
    benchRoot,
    bin: process.env.WICK_BENCH_BIN ?? path.join(gitTop(), "target", "release", "wick"),
    liveData: process.env.WICK_BENCH_LIVE_DATA ?? path.join(os.homedir(), ".local", "share", "wick-loop"),
    liveConfig: process.env.WICK_BENCH_LIVE_CONFIG ?? path.join(os.homedir(), ".config", "wick-loop"),
    repoRoot: gitTop(),
    idleMs: Number(process.env.WICK_BENCH_IDLE_MS ?? "20000"),
    sandbox: process.env.WICK_BENCH_NO_SANDBOX !== "1" && bwrapOk,
  };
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
      const exp0: Experiment = { name: raw.name, tasksRoot: raw.tasksRoot ?? path.join(benchRoot, "tasks"), arms: raw.arms ?? defaultArms(), armNames: raw.armNames ?? ["A1", "A2", "B"], repeats: raw.repeats ?? 3, waiveLongNudgeStop: raw.waiveLongNudgeStop === true, waiveAllOrNoneStop: raw.waiveAllOrNoneStop === true };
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
    const opts: RunOpts = { ...benchRunOpts(benchRoot, bwrapOk), only: flagValue(args, "--only") };
    const rows = await runExperiment(exp, opts);
    console.log("rows:", rows.length, "in", path.join(expDir, "results.jsonl"));
    return;
  }
  if (cmd === "memory") {
    const harness = flagValue(args, "--harness") ?? "pi";
    modelForHarness(harness);
    const bwrapOk = spawnSync("which", ["bwrap"], { encoding: "utf8" }).status === 0;
    const onSignal = () => { if (activeChild) killProc(activeChild); if (activeConfig) fs.rmSync(activeConfig, { recursive: true, force: true }); process.exit(130); };
    process.on("SIGINT", onSignal);
    process.on("SIGTERM", onSignal);
    const opts: RunOpts = benchRunOpts(benchRoot, bwrapOk);
    const countsFlag = flagValue(args, "--counts");
    const memOpts: MemoryOpts = {
      ...opts,
      mcp: args.includes("--mcp"),
      harness,
      memoryCounts: countsFlag ? countsFlag.split(",").map(Number).filter((n) => Number.isFinite(n) && n > 0) : [1, 3, 5],
      memoryRepeats: Number(flagValue(args, "--repeats") ?? "3"),
    };
    console.log(await memoryRun(memOpts));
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
  console.error("usage: bench.ts verify [task-root...] | run <experiment.json> [--only <task>] [--repeats n] [--held-back] | report <results.jsonl> [--held-back a,b] | memory [--harness pi|claude|agy] [--mcp] [--counts 1,3,5] [--repeats 3] | --selftest");
  process.exit(2);
}

if (!process.argv.includes("--selftest") && process.argv[2]) {
  main().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
}
