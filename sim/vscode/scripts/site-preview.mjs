// Capture the built site as a PR artifact without deploying it.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { access, mkdir, mkdtemp, readFile, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const site = join(root, "riscv/build/site");
const output = join(root, "riscv/build/preview");
const profile = await mkdtemp(join(tmpdir(), "crawdad-preview-"));
const types = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".json": "application/json",
  ".wasm": "application/wasm",
  ".png": "image/png",
};
const server = createServer(async (request, response) => {
  const pathname = new URL(request.url, "http://localhost").pathname;
  if (pathname === "/favicon.ico") {
    response.writeHead(204).end();
    return;
  }
  const file = resolve(site, `.${decodeURIComponent(pathname)}`);
  if (!file.startsWith(`${site}/`)) {
    response.writeHead(403).end();
    return;
  }
  try {
    const data = await readFile(file);
    response.writeHead(200, { "Content-Type": types[extname(file)] ?? "application/octet-stream" });
    response.end(data);
  } catch (error) {
    console.error(`preview: cannot read ${file}:`, error);
    response.writeHead(404).end("Not found");
  }
});

function capture(browser, url, file, size, scale = 1) {
  return new Promise((resolveCapture, reject) => {
    const child = spawn(
      browser,
      [
        "--headless",
        "--no-sandbox",
        "--disable-gpu",
        "--hide-scrollbars",
        `--user-data-dir=${profile}`,
        `--window-size=${size}`,
        `--force-device-scale-factor=${scale}`,
        "--virtual-time-budget=2000",
        `--screenshot=${file}`,
        url,
      ],
      { stdio: "inherit" },
    );
    child.once("error", reject);
    child.once("exit", (code) =>
      code === 0 ? resolveCapture() : reject(new Error(`browser exited with ${code}`)),
    );
  });
}

try {
  for (const page of ["14-zoom.html", "13-traps.html", "report.html"]) {
    await access(join(site, page));
  }
  await mkdir(output, { recursive: true });
  await new Promise((resolveListen, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolveListen);
  });
  const address = server.address();
  if (!address || typeof address === "string") throw new Error("preview server has no port");
  const base = `http://127.0.0.1:${address.port}`;
  const browser = process.env.CHROME ?? "google-chrome";
  await capture(browser, `${base}/14-zoom.html`, join(output, "machine-desktop.png"), "1440,1000");
  await capture(
    browser,
    `${base}/13-traps.html`,
    join(output, "traps-mobile.png"),
    "500,1055",
    0.8,
  );
  await capture(browser, `${base}/report.html`, join(output, "report-desktop.png"), "1440,1000");
  for (const file of ["machine-desktop.png", "traps-mobile.png", "report-desktop.png"]) {
    if ((await stat(join(output, file))).size === 0) throw new Error(`empty screenshot: ${file}`);
  }
  console.log(`Preview screenshots written to ${output}`);
} finally {
  await new Promise((resolveClose) => server.close(resolveClose));
  await rm(profile, { recursive: true, force: true });
}
