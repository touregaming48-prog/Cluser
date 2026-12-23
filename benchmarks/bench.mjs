#!/usr/bin/env node
/**
 * Suite de benchmarks reproductibles — NoNameProject (A13)
 *
 * Compare sur 5 scénarios standards + mesures OS natives réelles :
 * - Latence (ms) : Arbre UI + Delta vs baseline screenshots plein écran
 * - Tokens consommés : Arbre UI + Delta + Browser Bridge vs vision (~1 500 tok/frame)
 * - Empreinte RAM (Mo) et taille du binaire release `noname-mcp-server`
 *
 * Zéro dépendance externe. Fonctionne sur Windows et macOS.
 *
 * Usage :
 *   node benchmarks/bench.mjs [--skip-build] [--skip-live] [--iterations 5]
 */

import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const BIN_NAME =
  process.platform === "win32" ? "noname-mcp-server.exe" : "noname-mcp-server";
const BIN_PATH = path.join(ROOT, "target", "release", BIN_NAME);
const RESULTS_PATH = path.join(__dirname, "results.json");
const REPORT_PATH = path.join(__dirname, "REPORT.md");

const SCREENSHOT_BASELINE_TOKENS = 1500;
const SCREENSHOT_BASELINE_MS_PER_STEP = 450; // capture + encodage + transport vision conservateur
const REGION_FALLBACK_TOKENS = 250;

function parseArgs(argv) {
  const opts = {
    skipBuild: false,
    skipLive: false,
    iterations: 5,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--skip-build") opts.skipBuild = true;
    else if (a === "--skip-live") opts.skipLive = true;
    else if (a === "--iterations") {
      const next = Number(argv[i + 1]);
      if (Number.isInteger(next) && next >= 1 && next <= 50) {
        opts.iterations = next;
        i++;
      }
    }
  }
  return opts;
}

function median(values) {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  return sorted.length % 2 === 1
    ? sorted[mid]
    : (sorted[mid - 1] + sorted[mid]) / 2;
}

function round(num, digits = 2) {
  const factor = 10 ** digits;
  return Math.round(num * factor) / factor;
}

function measureProcessRamMb(pid) {
  if (!pid) return null;
  try {
    if (process.platform === "win32") {
      const out = execFileSync(
        "powershell",
        [
          "-NoProfile",
          "-Command",
          `(Get-Process -Id ${pid} -ErrorAction Stop).WorkingSet64`,
        ],
        { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }
      ).trim();
      const bytes = Number(out);
      if (Number.isFinite(bytes) && bytes > 0) {
        return round(bytes / (1024 * 1024), 2);
      }
    } else {
      const out = execFileSync("ps", ["-o", "rss=", "-p", String(pid)], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "ignore"],
      }).trim();
      const kb = Number(out);
      if (Number.isFinite(kb) && kb > 0) {
        return round(kb / 1024, 2);
      }
    }
  } catch {
    return null;
  }
  return null;
}

function getRustVersion() {
  try {
    return execFileSync("rustc", ["--version"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return "unknown";
  }
}

function parseTokensFromText(toolName, text) {
  if (toolName === "get_region_screenshot") {
    return REGION_FALLBACK_TOKENS;
  }
  const m = text.match(/\[tokens≈(\d+)/);
  if (m) return Number(m[1]);
  return Math.max(1, Math.ceil(text.length / 4));
}

class McpClient {
  constructor(binPath, args) {
    this.proc = spawn(binPath, args, {
      stdio: ["pipe", "pipe", "pipe"],
    });
    this.nextId = 1;
    this.buffer = "";
    this.pending = new Map();
    this.stderr = "";

    this.proc.stdout.setEncoding("utf8");
    this.proc.stdout.on("data", (chunk) => {
      this.buffer += chunk;
      let nl;
      while ((nl = this.buffer.indexOf("\n")) !== -1) {
        const line = this.buffer.slice(0, nl).trim();
        this.buffer = this.buffer.slice(nl + 1);
        if (!line) continue;
        try {
          const msg = JSON.parse(line);
          const waiter = this.pending.get(msg.id);
          if (waiter) {
            this.pending.delete(msg.id);
            waiter.resolve(msg);
          }
        } catch {
          // ignore non-JSON noise
        }
      }
    });

    this.proc.stderr.setEncoding("utf8");
    this.proc.stderr.on("data", (chunk) => {
      this.stderr += chunk;
    });

    this.proc.on("exit", (code) => {
      for (const [, waiter] of this.pending) {
        waiter.reject(new Error(`MCP exited early (code=${code})`));
      }
      this.pending.clear();
    });
  }

  get pid() {
    return this.proc.pid;
  }

  request(method, params = {}) {
    const id = this.nextId++;
    const payload = JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n";
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`Timeout waiting for ${method} (id=${id})`));
        }
      }, 15_000);
      this.pending.set(id, {
        resolve: (msg) => {
          clearTimeout(timer);
          resolve(msg);
        },
        reject: (err) => {
          clearTimeout(timer);
          reject(err);
        },
      });
      this.proc.stdin.write(payload);
    });
  }

  async initialize() {
    const start = performance.now();
    await this.request("initialize", {});
    return performance.now() - start;
  }

  async callTool(name, args = {}) {
    const start = performance.now();
    const resp = await this.request("tools/call", {
      name,
      arguments: args,
    });
    const latencyMs = performance.now() - start;
    const isError = Boolean(resp?.result?.isError);
    const text = resp?.result?.content?.[0]?.text ?? "";
    const tokens = isError ? 0 : parseTokensFromText(name, text);
    return {
      name,
      isError,
      text,
      latencyMs,
      tokens,
      bytes: Buffer.byteLength(text, "utf8"),
    };
  }

  async close() {
    if (this.proc.exitCode !== null) return;
    await new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.proc.kill();
        resolve();
      }, 1000);
      this.proc.once("exit", () => {
        clearTimeout(timer);
        resolve();
      });
      this.proc.stdin.end();
    });
  }
}

const SCENARIOS = [
  {
    id: "S1",
    name: "Bloc-notes : 5 actions groupées (`batch_actions` + delta)",
    frames: 5,
    calls: [
      { name: "get_ui_tree", args: { diff_only: false } },
      {
        name: "batch_actions",
        args: {
          actions: [
            { tool: "click_element", args: { id: 1 } },
            { tool: "type_text", args: { text: "Rapport V1" } },
            { tool: "click_element", args: { id: 2 } },
            { tool: "press_hotkey", args: { keys: ["Ctrl", "S"] } },
            { tool: "wait_ms", args: { ms: 10 } },
          ],
        },
      },
    ],
    note: "Inclut 10 ms de wait_ms réel",
  },
  {
    id: "S2",
    name: "Navigation Web filtrée (`filter` + delta)",
    frames: 2,
    calls: [
      {
        name: "get_ui_tree",
        args: { window_id: "mock-browser", filter: "adresse", diff_only: false },
      },
      {
        name: "get_ui_tree",
        args: { window_id: "mock-browser", diff_only: true },
      },
    ],
    note: "Ref Browser Bridge v2 : ~80 tok / ~5 ms",
  },
  {
    id: "S3",
    name: "Multi-Fenêtres & Multi-Écrans (`list_windows` + `window_id`)",
    frames: 2,
    calls: [
      { name: "list_windows", args: {} },
      {
        name: "get_ui_tree",
        args: { window_id: "mock-browser", diff_only: false },
      },
    ],
    note: "Fenêtre arrière-plan à x=-1280 sans vol de focus",
  },
  {
    id: "S4",
    name: "Bureau IA Isolé (`manage_desktop` + suivi PIDs)",
    frames: 4,
    calls: [
      { name: "manage_desktop", args: { action: "create" } },
      { name: "launch_app", args: { name: "notepad" } },
      { name: "manage_desktop", args: { action: "list" } },
      { name: "manage_desktop", args: { action: "close" } },
    ],
    note: "Cycle create → launch → list → close",
  },
  {
    id: "S5",
    name: "Fallback Zone Ciblée & Delta (`get_region_screenshot`)",
    frames: 3,
    calls: [
      { name: "get_ui_tree", args: { diff_only: false } },
      { name: "get_region_screenshot", args: { id: 2 } },
      { name: "get_ui_tree", args: { diff_only: true } },
    ],
    note: "Zone bornée (≤640×640, ~250 tok fallback)",
  },
];

async function runMockScenarios(iterations) {
  const results = [];
  let mockRamMb = null;
  const initTimes = [];

  for (const sc of SCENARIOS) {
    const runLatencies = [];
    const runTokens = [];
    let errors = 0;

    for (let it = 0; it < iterations; it++) {
      const client = new McpClient(BIN_PATH, ["--mock", "--no-ipc"]);
      try {
        const initMs = await client.initialize();
        initTimes.push(initMs);

        let totalMs = 0;
        let totalTokens = 0;
        for (const call of sc.calls) {
          const res = await client.callTool(call.name, call.args);
          if (res.isError) {
            errors++;
            throw new Error(
              `Scenario ${sc.id} tool ${call.name} failed: ${res.text}`
            );
          }
          totalMs += res.latencyMs;
          totalTokens += res.tokens;
        }
        if (mockRamMb === null && sc.id === "S1" && it === 0) {
          mockRamMb = measureProcessRamMb(client.pid);
        }
        runLatencies.push(totalMs);
        runTokens.push(totalTokens);
      } finally {
        await client.close();
      }
    }

    const medianMs = round(median(runLatencies), 2);
    const tokens = Math.round(median(runTokens));
    const baselineTokens = sc.frames * SCREENSHOT_BASELINE_TOKENS;
    const baselineMs = sc.frames * SCREENSHOT_BASELINE_MS_PER_STEP;
    const tokenReductionPct = round(
      (1 - tokens / baselineTokens) * 100,
      1
    );
    const speedup = round(baselineMs / Math.max(medianMs, 0.1), 1);

    results.push({
      id: sc.id,
      name: sc.name,
      frames: sc.frames,
      tokens,
      baselineTokens,
      tokenReductionPct,
      medianLatencyMs: medianMs,
      baselineLatencyMs: baselineMs,
      speedupVsScreenshot: speedup,
      errors,
      note: sc.note,
    });
  }

  return {
    initMedianMs: round(median(initTimes), 2),
    mockRamMb,
    scenarios: results,
  };
}

async function runLiveMeasurements() {
  const client = new McpClient(BIN_PATH, ["--no-ipc"]);
  try {
    const initMs = round(await client.initialize(), 2);
    const listRes = await client.callTool("list_windows", {});
    const windowCountMatch = listRes.text.match(/WINDOWS \((\d+)\)/);
    const windowCount = windowCountMatch ? Number(windowCountMatch[1]) : 0;

    const coldTree = await client.callTool("get_ui_tree", {
      diff_only: false,
    });
    const warmTree = await client.callTool("get_ui_tree", {
      diff_only: false,
    });
    const deltaTree = await client.callTool("get_ui_tree", {
      diff_only: true,
    });
    const region = await client.callTool("get_region_screenshot", {
      x: 0,
      y: 0,
      w: 64,
      h: 64,
    });
    const liveRamMb = measureProcessRamMb(client.pid);

    return {
      ok: true,
      initMs,
      liveRamMb,
      listWindows: {
        ok: !listRes.isError,
        windowCount,
        latencyMs: round(listRes.latencyMs, 2),
        tokens: listRes.tokens,
      },
      getUiTreeCold: {
        ok: !coldTree.isError,
        latencyMs: round(coldTree.latencyMs, 2),
        tokens: coldTree.tokens,
      },
      getUiTreeWarm: {
        ok: !warmTree.isError,
        latencyMs: round(warmTree.latencyMs, 2),
        tokens: warmTree.tokens,
      },
      getUiTreeDelta: {
        ok: !deltaTree.isError,
        latencyMs: round(deltaTree.latencyMs, 2),
        tokens: deltaTree.tokens,
      },
      getRegionScreenshot64: {
        ok: !region.isError,
        latencyMs: round(region.latencyMs, 2),
        payloadKb: round(region.bytes / 1024, 2),
        fallbackTokens: region.tokens,
      },
    };
  } catch (err) {
    return {
      ok: false,
      error: err.message,
    };
  } finally {
    await client.close();
  }
}

function buildReportMarkdown(data) {
  const { env, mock, live, totals } = data;
  const lines = [
    "# Rapport de Benchmarks — NoNameProject (`noname-mcp-server`)",
    "",
    `> Généré automatiquement par \`node benchmarks/bench.mjs\` le **${env.timestamp}**.`,
    "",
    "## Environnement & Empreinte",
    "",
    "| Paramètre | Valeur |",
    "| :--- | :--- |",
    `| OS / Arch | \`${env.platform} ${env.release} (${env.arch})\` |`,
    `| CPU | ${env.cpuModel} (${env.cpuCores} cœurs) |`,
    `| Node.js / Rust | \`${env.nodeVersion}\` · \`${env.rustcVersion}\` |`,
    `| Itérations (médiane) | ${env.iterations} |`,
    `| Taille binaire release | **${env.binarySizeMb.toFixed(2)} Mo** (\`${BIN_NAME}\`) |`,
    `| RAM serveur (` + "`--mock`" + `) | **${mock.mockRamMb ?? "n/a"} Mo** |`,
    `| RAM serveur (natif live) | **${live?.liveRamMb ?? "n/a"} Mo** |`,
    `| Init JSON-RPC (médiane) | **${mock.initMedianMs.toFixed(2)} ms** |`,
    "",
    "## 1. Comparatif 5 Scénarios Standards (vs Screenshots plein écran)",
    "",
    "> Baseline vision plein écran : **1 500 tokens / frame** et **~450 ms / étape** (capture + encodage + transport vision).",
    "",
    "| ID | Scénario | Frames | Tokens MCP | Baseline Vision | Économie | Latence médiane | Note |",
    "| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :--- |",
  ];

  for (const s of mock.scenarios) {
    lines.push(
      `| **${s.id}** | ${s.name} | ${s.frames} | **${s.tokens}** | ${s.baselineTokens} | **−${s.tokenReductionPct.toFixed(1)} %** | **${s.medianLatencyMs.toFixed(2)} ms** | ${s.note} |`
    );
  }

  lines.push(
    `| **Total** | **5 scénarios combinés** | **${totals.frames}** | **${totals.tokens}** | **${totals.baselineTokens}** | **−${totals.tokenReductionPct.toFixed(1)} %** | **${totals.totalMedianLatencyMs.toFixed(2)} ms** | **${totals.tokenMultiplier}× moins de tokens** |`,
    ""
  );

  lines.push("## 2. Mesures OS Natives Réelles (sans `--mock`)", "");
  if (live && live.ok) {
    lines.push(
      "| Mesure native (lecture seule) | Statut | Latence | Coût / Taille |",
      "| :--- | :---: | :---: | :---: |",
      `| \`list_windows\` (${live.listWindows.windowCount} fenêtres) | ${live.listWindows.ok ? "✅" : "⚠️"} | **${live.listWindows.latencyMs.toFixed(2)} ms** | ${live.listWindows.tokens} tok |`,
      `| \`get_ui_tree\` (cold) | ${live.getUiTreeCold.ok ? "✅" : "⚠️"} | **${live.getUiTreeCold.latencyMs.toFixed(2)} ms** | ${live.getUiTreeCold.tokens} tok |`,
      `| \`get_ui_tree\` (warm) | ${live.getUiTreeWarm.ok ? "✅" : "⚠️"} | **${live.getUiTreeWarm.latencyMs.toFixed(2)} ms** | ${live.getUiTreeWarm.tokens} tok |`,
      `| \`get_ui_tree\` (delta) | ${live.getUiTreeDelta.ok ? "✅" : "⚠️"} | **${live.getUiTreeDelta.latencyMs.toFixed(2)} ms** | ${live.getUiTreeDelta.tokens} tok |`,
      `| \`get_region_screenshot\` (64×64) | ${live.getRegionScreenshot64.ok ? "✅" : "⚠️"} | **${live.getRegionScreenshot64.latencyMs.toFixed(2)} ms** | ${live.getRegionScreenshot64.payloadKb.toFixed(1)} Ko (~${live.getRegionScreenshot64.fallbackTokens} tok) |`,
      `| RAM réelle du processus (\`WorkingSet\`) | ✅ | — | **${live.liveRamMb ?? "n/a"} Mo** |`,
      ""
    );
  } else {
    lines.push(
      `> Mesures OS natives ignorées ou indisponibles (${live?.error ?? "--skip-live"}).`,
      ""
    );
  }

  lines.push(
    "## 3. Références Complémentaires (A9 & B9)",
    "",
    "| Optimisation | Avant | Après | Gain |",
    "| :--- | :---: | :---: | :---: |",
    "| **A9 — Explorateur Windows** | 1 479 tok | 686 tok | **−53,6 %** |",
    "| **A9 — Google Chrome (UIA)** | 830 tok | 423 tok | **−49,0 %** |",
    "| **A9 — VS Code (Electron)** | 1 103 tok | 553 tok | **−49,9 %** |",
    "| **B9 — Browser Bridge v2 (DOM JSON)** | ~1 500 tok (screenshot) | ~80 tok (~5 ms) | **−94,7 %** |",
    "",
    "## Reproduire ce benchmark",
    "",
    "```bash",
    "node benchmarks/bench.mjs                 # build release + 5 scénarios + mesures OS réelles",
    "node benchmarks/bench.mjs --skip-build    # réutilise target/release/noname-mcp-server",
    "node benchmarks/bench.mjs --skip-live     # CI headless sans bureau interactif",
    "node benchmarks/bench.mjs --iterations 10 # affine la médiane",
    "```",
    ""
  );

  return lines.join("\n");
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (!opts.skipBuild) {
    console.log("Building release binary: noname-mcp-server...");
    execFileSync("cargo", ["build", "--release", "-p", "noname-mcp-server"], {
      cwd: ROOT,
      stdio: "inherit",
    });
  }

  if (!fs.existsSync(BIN_PATH)) {
    throw new Error(
      `Release binary not found at ${BIN_PATH}. Run without --skip-build first.`
    );
  }

  const binarySizeBytes = fs.statSync(BIN_PATH).size;
  const cpuInfo = os.cpus();
  const env = {
    timestamp: new Date().toISOString(),
    platform: process.platform,
    release: os.release(),
    arch: process.arch,
    cpuModel: cpuInfo[0]?.model?.trim() || "Unknown CPU",
    cpuCores: cpuInfo.length,
    nodeVersion: process.version,
    rustcVersion: getRustVersion(),
    iterations: opts.iterations,
    binarySizeBytes,
    binarySizeMb: round(binarySizeBytes / (1024 * 1024), 2),
  };

  console.log(`Running 5 standard scenarios (${opts.iterations} iterations)...`);
  const mock = await runMockScenarios(opts.iterations);

  let live = null;
  if (!opts.skipLive) {
    console.log("Running live native OS measurements (read-only)...");
    live = await runLiveMeasurements();
  }

  const totalFrames = mock.scenarios.reduce((a, s) => a + s.frames, 0);
  const totalTokens = mock.scenarios.reduce((a, s) => a + s.tokens, 0);
  const totalBaselineTokens = mock.scenarios.reduce(
    (a, s) => a + s.baselineTokens,
    0
  );
  const totalMedianLatencyMs = round(
    mock.scenarios.reduce((a, s) => a + s.medianLatencyMs, 0),
    2
  );
  const totals = {
    frames: totalFrames,
    tokens: totalTokens,
    baselineTokens: totalBaselineTokens,
    tokenReductionPct: round(
      (1 - totalTokens / totalBaselineTokens) * 100,
      1
    ),
    tokenMultiplier: round(totalBaselineTokens / Math.max(totalTokens, 1), 1),
    totalMedianLatencyMs,
  };

  const payload = { env, mock, live, totals };
  fs.writeFileSync(RESULTS_PATH, JSON.stringify(payload, null, 2) + "\n", "utf8");
  fs.writeFileSync(REPORT_PATH, buildReportMarkdown(payload), "utf8");

  console.log("\n=== Benchmark Summary ===");
  console.log(`Binary size: ${env.binarySizeMb.toFixed(2)} Mo`);
  console.log(
    `RAM: mock=${mock.mockRamMb ?? "n/a"} Mo, live=${live?.liveRamMb ?? "n/a"} Mo`
  );
  console.log(
    `Total tokens (5 scenarios): ${totals.tokens} vs ${totals.baselineTokens} (-${totals.tokenReductionPct}% | ${totals.tokenMultiplier}x fewer)`
  );
  console.log(`Total median latency: ${totals.totalMedianLatencyMs} ms`);
  console.log(`Saved: ${REPORT_PATH}`);
  console.log(`Saved: ${RESULTS_PATH}`);
}

main().catch((err) => {
  console.error("Benchmark failed:", err);
  process.exit(1);
});
