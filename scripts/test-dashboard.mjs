// Opens the floating dashboard in the installed Windows app and checks that it renders.
// Usage: node scripts/test-dashboard.mjs <path to kadooberry.exe> (as administrator, on a CI machine)
import { execFileSync, spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";

const port = 9333;
// An elevated app does not take WebView2 overrides from the environment, so set the machine policy.
const policy = "HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
execFileSync("reg", ["add", policy, "/v", "kadooberry.exe", "/d", `--remote-debugging-port=${port}`, "/f"]);
const app = spawn(process.argv[2], { stdio: "ignore" });

async function evaluate(page, expression) {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(3000) })).json();
  const target = targets.find(t => t.type === "page" && (page === "mini") === t.url.endsWith("/mini.html"));
  if (!target) throw new Error(`The ${page} window has no page`);
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  try {
    return await new Promise((resolve, reject) => {
      setTimeout(() => reject(new Error(`The ${page} window does not respond`)), 3000);
      socket.onerror = () => reject(new Error(`Cannot reach the ${page} window`));
      socket.onopen = () => socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression } }));
      socket.onmessage = e => resolve(JSON.parse(e.data).result?.result?.value);
    });
  } finally { socket.close(); }
}
async function until(page, expression) {
  let last;
  for (let i = 0; i < 40; i++) {
    try {
      last = await evaluate(page, expression);
      if (last) return last;
    } catch (e) { last = e.message; }
    await sleep(1000);
  }
  throw new Error(`${page}: ${expression} never passed (${last})`);
}

let code = 0;
try {
  await until("main", 'typeof model === "object" && !!model');
  console.log("Version:", await until("main", 'document.getElementById("app-version").textContent'));
  await evaluate("main", 'document.getElementById("mini").click()');
  console.log("Dashboard:", await until("mini",
    'document.getElementById("traffic").textContent === "No active session" && document.body.innerText'));
} catch (e) {
  console.error(e.message);
  console.error(app.exitCode === null ? "The app is still running" : `The app exited with ${app.exitCode}`);
  console.error(execFileSync("powershell", ["-NoProfile", "-Command",
    "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ForEach-Object CommandLine"], { encoding: "utf8" }));
  code = 1;
} finally {
  app.kill();
  execFileSync("reg", ["delete", policy, "/v", "kadooberry.exe", "/f"]);
}
process.exit(code);
