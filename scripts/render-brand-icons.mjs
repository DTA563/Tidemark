import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const require = createRequire(import.meta.url);
const { chromium } = require(path.join(repoRoot, "ui", "node_modules", "@playwright", "test"));

function resolveLocalChromium() {
  const cacheRoot = path.join(process.env.LOCALAPPDATA ?? "", "ms-playwright");
  if (!fs.existsSync(cacheRoot)) return undefined;
  const dirs = fs
    .readdirSync(cacheRoot)
    .filter((name) => /^chromium-\d+$/.test(name))
    .sort((a, b) => Number(b.split("-")[1]) - Number(a.split("-")[1]));
  for (const dir of dirs) {
    const exe = path.join(cacheRoot, dir, "chrome-win64", "chrome.exe");
    if (fs.existsSync(exe)) return exe;
  }
  return undefined;
}

function encodePngIco(entries) {
  const count = entries.length;
  const headerSize = 6;
  const dirSize = count * 16;
  const totalBytes =
    headerSize + dirSize + entries.reduce((sum, item) => sum + item.png.length, 0);
  const out = Buffer.alloc(totalBytes);

  out.writeUInt16LE(0, 0); // reserved
  out.writeUInt16LE(1, 2); // type 1 = ICO
  out.writeUInt16LE(count, 4);

  let dataOffset = headerSize + dirSize;
  for (let i = 0; i < count; i += 1) {
    const { size, png } = entries[i];
    const dirOffset = headerSize + i * 16;
    const dimByte = size >= 256 ? 0 : size;

    out.writeUInt8(dimByte, dirOffset);
    out.writeUInt8(dimByte, dirOffset + 1);
    out.writeUInt8(0, dirOffset + 2); // color count
    out.writeUInt8(0, dirOffset + 3); // reserved
    out.writeUInt16LE(1, dirOffset + 4); // planes
    out.writeUInt16LE(32, dirOffset + 6); // bpp
    out.writeUInt32LE(png.length, dirOffset + 8);
    out.writeUInt32LE(dataOffset, dirOffset + 12);

    png.copy(out, dataOffset);
    dataOffset += png.length;
  }

  return out;
}

async function renderSvgToPngBuffer(page, svgMarkup, width, height) {
  await page.setViewportSize({ width, height });
  await page.setContent(
    `<!doctype html>
    <html>
      <body style="margin:0;padding:0;width:${width}px;height:${height}px;overflow:hidden;background:transparent;display:flex;align-items:center;justify-content:center;">
        <div style="width:${width}px;height:${height}px;display:block;">${svgMarkup}</div>
      </body>
    </html>`,
    { waitUntil: "load" },
  );
  await page.evaluate(() => {
    const svg = document.querySelector("svg");
    if (svg) {
      svg.setAttribute("width", "100%");
      svg.setAttribute("height", "100%");
    }
  });
  return await page.screenshot({ type: "png", omitBackground: true });
}

async function renderWideTilePngBuffer(page, logoSvg) {
  await page.setViewportSize({ width: 310, height: 150 });
  await page.setContent(
    `<!doctype html>
    <html>
      <body style="margin:0;padding:0;width:310px;height:150px;overflow:hidden;background:#070B10;background-image:radial-gradient(60% 60% at 24% 30%, rgba(61,214,198,0.18), transparent 70%), radial-gradient(45% 50% at 86% 24%, rgba(242,177,76,0.10), transparent 70%);display:flex;align-items:center;justify-content:center;gap:16px;font-family:'Segoe UI',system-ui,sans-serif;color:#E9F3F6;">
        <div style="width:76px;height:76px;flex:0 0 auto;">${logoSvg}</div>
        <div style="display:flex;flex-direction:column;gap:4px;">
          <div style="font-size:24px;font-weight:700;letter-spacing:-0.02em;line-height:1;">Tidemark</div>
          <div style="font-size:12px;font-weight:500;color:#A9BEC7;">Memory &amp; Leak Advisor</div>
        </div>
      </body>
    </html>`,
    { waitUntil: "load" },
  );
  return await page.screenshot({ type: "png", omitBackground: false });
}

async function renderPreviewSheet(page, assets, outputPath) {
  const b64 = (buf) => `data:image/png;base64,${buf.toString("base64")}`;
  await page.setViewportSize({ width: 920, height: 470 });
  await page.setContent(
    `<!doctype html>
    <html>
      <body style="margin:0;padding:24px;background:#0B1218;color:#E9F3F6;font-family:'Segoe UI',system-ui,sans-serif;">
        <div style="font-size:18px;font-weight:700;margin-bottom:4px;">Tidemark — Rendered Production Brand Assets</div>
        <div style="font-size:12px;color:#A9BEC7;margin-bottom:20px;">The Tide Staff &amp; Porthole (Healthy Calm Teal vs. Leak Flagged Illuminated Yellow)</div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:18px;">
          <div style="background:#101A22;border:1px solid rgba(160,220,235,0.16);border-radius:14px;padding:16px;">
            <div style="font-size:13px;font-weight:600;color:#3DD6C6;margin-bottom:12px;">Healthy / Calm State</div>
            <div style="display:flex;align-items:center;gap:18px;margin-bottom:14px;">
              <img src="${b64(assets.icon128)}" width="96" height="96" />
              <img src="${b64(assets.icon32)}" width="32" height="32" />
              <div style="background:#1C1C1C;border:1px solid rgba(255,255,255,0.12);border-radius:8px;padding:6px 10px;display:flex;align-items:center;gap:8px;">
                <img src="${b64(assets.trayHealthy)}" width="16" height="16" />
                <span style="font-size:12px;color:#ECECEC;">Dark Tray</span>
              </div>
              <div style="background:#F3F3F3;border:1px solid rgba(0,0,0,0.12);border-radius:8px;padding:6px 10px;display:flex;align-items:center;gap:8px;">
                <img src="${b64(assets.trayHealthy)}" width="16" height="16" />
                <span style="font-size:12px;color:#1F1F1F;">Light Tray</span>
              </div>
            </div>
          </div>
          <div style="background:#101A22;border:1px solid rgba(242,177,76,0.28);border-radius:14px;padding:16px;">
            <div style="font-size:13px;font-weight:600;color:#FFE066;margin-bottom:12px;">Leak Flagged — Lit Up Yellow</div>
            <div style="display:flex;align-items:center;gap:18px;margin-bottom:14px;">
              <img src="${b64(assets.alert128)}" width="96" height="96" />
              <img src="${b64(assets.trayAlert)}" width="32" height="32" />
              <div style="background:#1C1C1C;border:1px solid rgba(255,255,255,0.12);border-radius:8px;padding:6px 10px;display:flex;align-items:center;gap:8px;">
                <img src="${b64(assets.trayAlert)}" width="16" height="16" />
                <span style="font-size:12px;color:#ECECEC;">Dark Tray</span>
              </div>
              <div style="background:#F3F3F3;border:1px solid rgba(0,0,0,0.12);border-radius:8px;padding:6px 10px;display:flex;align-items:center;gap:8px;">
                <img src="${b64(assets.trayAlert)}" width="16" height="16" />
                <span style="font-size:12px;color:#1F1F1F;">Light Tray</span>
              </div>
            </div>
          </div>
        </div>
        <div style="margin-top:16px;background:#101A22;border:1px solid rgba(160,220,235,0.16);border-radius:14px;padding:16px;display:flex;align-items:center;gap:24px;">
          <div>
            <div style="font-size:12px;color:#A9BEC7;margin-bottom:8px;">Microsoft Store Wide Tile (310×150)</div>
            <img src="${b64(assets.wide310)}" width="310" height="150" style="border-radius:8px;border:1px solid rgba(160,220,235,0.16);" />
          </div>
          <div>
            <div style="font-size:12px;color:#A9BEC7;margin-bottom:8px;">Square 150×150 / 50×50 / 44×44</div>
            <div style="display:flex;align-items:end;gap:14px;">
              <img src="${b64(assets.sq150)}" width="96" height="96" />
              <img src="${b64(assets.store50)}" width="50" height="50" />
              <img src="${b64(assets.sq44)}" width="44" height="44" />
            </div>
          </div>
        </div>
      </body>
    </html>`,
    { waitUntil: "load" },
  );
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  await page.screenshot({ path: outputPath });
}

async function main() {
  const brandDir = path.join(repoRoot, "assets", "brand");
  const logoSvg = fs.readFileSync(path.join(brandDir, "tidemark-logo.svg"), "utf8");
  const alertSvg = fs.readFileSync(path.join(brandDir, "tidemark-logo-alert.svg"), "utf8");
  const trayHealthySvg = fs.readFileSync(path.join(brandDir, "tidemark-tray-healthy.svg"), "utf8");
  const trayAlertSvg = fs.readFileSync(path.join(brandDir, "tidemark-tray-alert.svg"), "utf8");

  const browser = await chromium.launch({
    executablePath: resolveLocalChromium(),
    headless: true,
  });

  try {
    const context = await browser.newContext({ deviceScaleFactor: 1 });
    const page = await context.newPage();

    const icoSizes = [16, 24, 32, 48, 64, 128, 256];
    const icoEntries = [];
    for (const size of icoSizes) {
      const svg = size <= 24 ? trayHealthySvg : logoSvg;
      const png = await renderSvgToPngBuffer(page, svg, size, size);
      icoEntries.push({ size, png });
    }

    const icon32 = icoEntries.find((e) => e.size === 32).png;
    const icon128 = icoEntries.find((e) => e.size === 128).png;
    const icon256 = icoEntries.find((e) => e.size === 256).png;
    const trayHealthy = await renderSvgToPngBuffer(page, trayHealthySvg, 32, 32);
    const trayAlert = await renderSvgToPngBuffer(page, trayAlertSvg, 32, 32);

    const store50 = await renderSvgToPngBuffer(page, logoSvg, 50, 50);
    const sq44 = await renderSvgToPngBuffer(page, logoSvg, 44, 44);
    const sq150 = await renderSvgToPngBuffer(page, logoSvg, 150, 150);
    const wide310 = await renderWideTilePngBuffer(page, logoSvg);

    const appIconsDir = path.join(repoRoot, "crates", "ra-app", "icons");
    const msixAssetsDir = path.join(repoRoot, "packaging", "msix", "Assets");
    fs.mkdirSync(appIconsDir, { recursive: true });
    fs.mkdirSync(msixAssetsDir, { recursive: true });

    fs.writeFileSync(path.join(appIconsDir, "32x32.png"), icon32);
    fs.writeFileSync(path.join(appIconsDir, "128x128.png"), icon128);
    fs.writeFileSync(path.join(appIconsDir, "128x128@2x.png"), icon256);
    fs.writeFileSync(path.join(appIconsDir, "icon.ico"), encodePngIco(icoEntries));
    fs.writeFileSync(path.join(appIconsDir, "tray-healthy.png"), trayHealthy);
    fs.writeFileSync(path.join(appIconsDir, "tray-alert.png"), trayAlert);

    fs.writeFileSync(path.join(msixAssetsDir, "StoreLogo.png"), store50);
    fs.writeFileSync(path.join(msixAssetsDir, "Square44x44Logo.png"), sq44);
    fs.writeFileSync(path.join(msixAssetsDir, "Square150x150Logo.png"), sq150);
    fs.writeFileSync(path.join(msixAssetsDir, "Wide310x150Logo.png"), wide310);

    const previewPath = process.env.TIDEMARK_ICON_PREVIEW;
    if (previewPath) {
      const alert128 = await renderSvgToPngBuffer(page, alertSvg, 128, 128);
      await renderPreviewSheet(
        page,
        { icon32, icon128, alert128, trayHealthy, trayAlert, store50, sq44, sq150, wide310 },
        previewPath,
      );
    }

    console.log("Rendered brand icons and MSIX assets successfully.");
  } finally {
    await browser.close();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
