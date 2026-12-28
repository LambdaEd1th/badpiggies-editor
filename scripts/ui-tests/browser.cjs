"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { chromium } = require("playwright-core");
const { PNG } = require("pngjs");

const shell = process.env.NSH_URL || "http://127.0.0.1:8937";
const output = path.resolve(__dirname, "../../target/ui-tests");

async function expectSyntaxColors(page, words) {
  // NSH tokenizes asynchronously. Check the actual runs on one line, not the input proxy.
  await page.waitForFunction(words => [...document.querySelectorAll("div[aria-label]")].some(line => {
    if (!line.getAttribute("aria-label").includes(words[0])) return false;
    const runs = [...line.children];
    const tokens = words.map(word => runs.find(run => run.textContent === word));
    return tokens.every(Boolean) && new Set(tokens.map(run => getComputedStyle(run).color)).size === words.length;
  }), words);
}

async function captureLevel(canvas, filename = "level-canvas.png") {
  // Worker readiness precedes its first textured frame. Sample the middle of
  // the viewport so the UI chrome and selection handles cannot pass this test.
  for (let attempt = 0; attempt < 30; attempt++) {
    const bytes = await canvas.screenshot();
    const { width, height, data } = PNG.sync.read(bytes);
    const palette = new Set();
    for (let y = Math.floor(height / 4); y < 3 * height / 4; y += 4) {
      for (let x = Math.floor(width / 4); x < 3 * width / 4; x += 4) {
        const i = 4 * (y * width + x);
        palette.add((data[i] >> 4) * 256 + (data[i + 1] >> 4) * 16 + (data[i + 2] >> 4));
      }
    }
    if (palette.size > 30) return fs.writeFile(path.join(output, filename), bytes);
    await new Promise(resolve => setTimeout(resolve, 250));
  }
  throw new Error("The level did not produce a textured frame");
}

async function drawTools(page) {
  await page.getByRole("button", { name: "Draw Terrain (P)", exact: true }).click();
  const tools = page.getByTestId("stage-tools");
  await tools.getByRole("button", { name: "Rectangle", exact: true }).waitFor();
  await page.mouse.move(0, 0);
  await tools.screenshot({ path: path.join(output, "shell-draw-tools.png") });
  const count = tools.getByRole("textbox", { name: "Curve Nodes", exact: true });
  const initial = Number(await count.inputValue());
  await count.press("ArrowUp");
  assert.equal(Number(await count.inputValue()), initial + 1);
  await count.press("ArrowDown");
  assert.equal(Number(await count.inputValue()), initial);
  await tools.getByRole("button", { name: "Select (V)", exact: true }).click();
}

async function dragBetween(page, from, to) {
  const a = await from.boundingBox(), b = await to.boundingBox();
  assert.ok(a && b, "Both drag endpoints must be visible");
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 12 });
  await page.mouse.up();
}

async function snapshot(browser, name, viewport, settings, colorScheme) {
  const page = await browser.newPage({ viewport, locale: "en-US", colorScheme });
  try {
    await page.goto(shell);
    await page.getByTestId("empty-workspace").waitFor();
    await page.getByTestId("open-file").waitFor();
    await page.waitForFunction(() => [...document.images].some(i => i.naturalWidth >= 700 && i.clientWidth > 120));
    assert.equal(await page.getByTestId("objects-pane").count(), 0);
    if (settings) {
      await page.getByRole("button", { name: /^(Settings|设置)$/ }).click();
      await page.getByText("LambdaEd1th", { exact: true }).waitFor();
    }
    await page.evaluate(() => document.fonts.ready);
    await page.mouse.move(0, 0);
    const width = await page.evaluate(() => document.documentElement.scrollWidth);
    assert.ok(width <= viewport.width, name + " overflows horizontally");
    await page.screenshot({ path: path.join(output, name + ".png"), animations: "disabled" });
  } finally {
    await page.close();
  }
}

async function switchLanguage(browser) {
  const page = await browser.newPage({ locale: "fr-CA", viewport: { width: 1440, height: 900 } });
  try {
    await page.addInitScript(() => {
      const key = "nsh:io.github.lambdaed1th.badpiggies-editor:language";
      if (localStorage.getItem(key) === null) localStorage.setItem(key, "ar");
    });
    await page.goto(shell);
    await page.getByRole("button", { name: "Paramètres", exact: true }).click();
    assert.equal(await page.locator("html").getAttribute("lang"), "fr-FR");
    await page.getByText("Français", { exact: true }).click();
    const chinese = page.getByRole("option", { name: "中文", exact: true });
    await chinese.waitFor();
    assert.deepEqual((await page.getByRole("option").allInnerTexts()).sort(),
      ["English", "Español", "Français", "Русский", "中文"].sort());
    await expectCenteredHighlight(chinese, 40);
    await chinese.click();
    await page.getByRole("button", { name: "关闭", exact: true }).click();
    await page.getByRole("button", { name: "文件", exact: true }).waitFor();
    await page.getByRole("button", { name: "打开文件", exact: true }).waitFor();
    await page.screenshot({ path: path.join(output, "shell-zh.png") });
    await page.reload();
    await page.getByRole("button", { name: "打开文件", exact: true }).waitFor();
    assert.equal(await page.locator("html").getAttribute("lang"), "zh-CN");
  } finally {
    await page.close();
  }
}

async function applicationLogs(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 900 } });
  try {
    await page.goto(shell);
    await page.getByRole("button", { name: "Settings", exact: true }).click();
    await page.getByRole("button", { name: "View application logs", exact: true }).click();
    const record = page.getByText(/\[INFO\] Starting Bad Piggies Editor/);
    await record.waitFor();
    await page.getByText(/\[INFO\] Processing Worker pool initialized/).waitFor();
    const lines = page.getByText(/^\[(?:INFO|WARN|ERROR)\] /);
    const visible = (await lines.allInnerTexts()).join("\n");
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Export Log", exact: true }).click();
    const file = await download;
    assert.equal(file.suggestedFilename(), "badpiggies-editor.log");
    assert.equal(await fs.readFile(await file.path(), "utf8"), visible);
    await page.getByRole("button", { name: "Clear", exact: true }).click();
    await lines.first().waitFor({ state: "hidden" });
  } finally {
    await page.close();
  }
}

async function expectCenteredHighlight(row, minHeight, minParts = 1) {
  await row.hover();
  const { height, offsets } = await row.evaluate(option => {
    const { top, height } = option.getBoundingClientRect();
    const offsets = [...option.querySelectorAll("img, span")].map(part => {
      const rect = part.getBoundingClientRect();
      return rect.top + rect.height / 2 - (top + height / 2);
    });
    return { height, offsets };
  });
  assert.ok(height >= minHeight, row + " must keep a full-size click target");
  assert.ok(offsets.length >= minParts && offsets.every(dy => Math.abs(dy) <= 1),
    row + " contents must be centered in their highlight, offsets: " + offsets);
  await row.page().waitForFunction(el => getComputedStyle(el).backgroundColor !== "rgba(0, 0, 0, 0)",
    await row.elementHandle(), { timeout: 3000 });
}

async function openCommands(page) {
  await page.getByTestId("open-commands").click();
  await expectCenteredHighlight(page.getByTestId("command-palette").getByRole("option").first(), 44, 2);
}

async function smoke(browser) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: "en-US", colorScheme: "dark" });
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const button = name => page.getByRole("button", { name, exact: true });
  async function pick(action, file) {
    await button(/^(File|文件)$/).click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: action }).click();
    await (await chooser).setFiles(file);
  }
  try {
    await page.goto(shell);
    await openCommands(page);
    await page.keyboard.press("Escape");
    await page.getByTestId("command-palette").waitFor({ state: "detached" });
    await button(/^(New Level|新建关卡)$/).click();
    const viewport = page.locator("#editor-canvas.renderer-ready");
    await viewport.waitFor();
    const surface = await viewport.elementHandle();
    const menus = page.getByRole("toolbar", { name: "Menus" });
    await menus.getByRole("button", { name: "View", exact: true }).waitFor();
    const tree = menus.getByRole("button", { name: "Object List", exact: true });
    await tree.click();
    await page.getByTestId("objects-pane").waitFor({ state: "detached" });
    await tree.click();
    await page.getByTestId("objects-pane").waitFor();
    assert.ok(await surface.evaluate(node => node.isConnected), "Toggling the tree must preserve the viewport");
    await pick(/Import.*(?:YAML|Text)|导入.*(?:YAML|文本)/i, {
      name: "Hierarchy.yaml", mimeType: "text/yaml",
      buffer: Buffer.from("roots: [0, 1]\nobjects:\n"
        + ["Group A", "Group B"].map(name =>
          "  - !Parent {name: " + name + ", position: {x: 0, y: 0, z: 0}, children: [], parent: null}"
        ).join("\n")),
    });
    const object = name => page.getByRole("treeitem", { name, exact: true }).first();
    await object("Group B").click();
    const mod = process.platform === "darwin" ? "Meta" : "Control";
    await page.keyboard.press(mod + "+d");
    await page.locator("[data-testid^=tree-row-]").nth(2).waitFor();
    await page.keyboard.press(mod + "+z");
    await page.locator("[data-testid^=tree-row-]").nth(2).waitFor({ state: "detached" });
    await dragBetween(page, object("Group A"), object("Group B"));
    // NSH recycles tree nodes, so DOM order need not match visual order.
    await page.getByRole("treeitem", { name: "Group A", level: 2 }).waitFor();
    assert.ok((await object("Group A").boundingBox()).y > (await object("Group B").boundingBox()).y);
    const tabs = page.locator("[data-testid^=document-tab-]");
    await button(/^(New Level|新建关卡)$/).click();
    const expectedFirst = await tabs.nth(1).innerText();
    await dragBetween(page, tabs.first().getByRole("tab"), tabs.nth(1));
    await page.waitForFunction(title =>
      document.querySelector('[data-testid="document-tab-0"]')?.innerText === title, expectedFirst);
    if (process.env.LEVEL_FIXTURE) {
      await pick(/Open Level File|打开关卡文件/, path.resolve(process.env.LEVEL_FIXTURE));
      await object("e2dTerrainBase").click();
      await page.getByText(/^(Terrain Data|地形数据)$/).waitFor();
      await captureLevel(page.locator("#editor-canvas.renderer-ready"));
      const terrain = object("e2dTerrainBase");
      const pane = page.getByTestId("properties-pane");
      await page.mouse.move(0, 0);
      await pane.screenshot({ path: path.join(output, "shell-terrain-pane.png") });
      await drawTools(page);
      const position = pane.getByRole("spinbutton").getByRole("textbox", { name: /^(Position|位置) X$/ });
      await position.fill("12.5");
      await position.press("ArrowUp");
      await position.press("Tab");
      await page.getByRole("treeitem").filter({hasNotText: "e2dTerrainBase"}).first().click();
      await terrain.click();
      assert.equal(await position.inputValue(), "12.6", "X step must persist in the level");
      const opacity = pane.getByRole("slider", { name: /opacity|透明度/i });
      await opacity.press("End");
      await opacity.press("ArrowLeft");
      const alpha = await opacity.getAttribute("aria-valuenow");
      assert.ok(+alpha > 0 && +alpha < 1, "Opacity should accept a non-opaque value");
      await pane.getByRole("button", { name: /^(Fill Color|填充颜色)$/ }).click();
      const hex = page.getByRole("textbox", { name: /^(Fill Color|填充颜色)$/ });
      await hex.fill("#336699");
      await hex.press("Enter");
      await hex.press("Escape");
      await pane.getByRole("button", { name: /^(Fill Color|填充颜色)$/ }).click();
      assert.equal((await hex.inputValue()).toLowerCase(), "#336699");
      assert.equal(await opacity.getAttribute("aria-valuenow"), alpha);
      await hex.press("Escape");
      await terrain.click({ button: "right" });
      const rowMenu = page.getByRole("menu");
      const copy = rowMenu.getByRole("menuitem", { name: /^(Copy|复制)$/ });
      await expectCenteredHighlight(copy, 40, 2);
      await copy.click();
      await rowMenu.waitFor({ state: "hidden" });
    }
    await pick(/Import XML Save|导入 XML 存档/, {
      name: "Progress.xml", mimeType: "application/xml",
      buffer: Buffer.from('<data><Int key="coins" value="42" /></data>'),
    });
    await page.getByRole("tab", {name: /^(Split|拆分视图)$/}).click();
    await expectSyntaxColors(page, ["Int", "key", '"coins"']);
    await button(/^(Find in document|在文档中查找)$/).click();
    await page.getByPlaceholder(/^(Find|查找)$/).fill("coins");
    await page.getByText(/^[01]\/1$/).waitFor();
    await page.getByPlaceholder(/^(Replace|替换)$/).fill("tokens");
    await button(/^(Replace All|全部替换)$/).click();
    await page.waitForFunction(() => [...document.querySelectorAll("input")]
      .some(input => /^(Key|键)$/i.test(input.getAttribute("aria-label") || "") && input.value === "tokens"));
    await expectSyntaxColors(page, ["Int", "key", '"tokens"']);
    const saveTab = page.locator("[data-testid^=document-tab-]").filter({ hasText: "Progress.xml" });
    const closeTab = saveTab.getByRole("button", { name: "Close Tab" });
    await closeTab.click();
    const confirm = page.getByRole("alertdialog");
    await confirm.getByRole("button", { name: "Cancel" }).click();
    await closeTab.click();
    await confirm.getByRole("button", { name: "Discard and Close" }).click();
    await saveTab.waitFor({ state: "detached" });
    assert.deepEqual(errors, []);
  } catch (error) {
    await page.screenshot({ path: path.join(output, "smoke-failure.png") });
    throw new Error([error.message, ...errors].join("\n"), { cause: error });
  } finally {
    await page.close();
  }
}

async function resizeWorkspace(browser) {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: "en-US" });
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  const pane = page.getByTestId("objects-pane");
  const divider = page.getByRole("slider", { name: "Resize panels" }).first();
  const width = async () => Math.round((await pane.boundingBox()).width);
  const waitWidth = n => page.waitForFunction(expected => {
    const pane = document.querySelector('[data-testid="objects-pane"]');
    return pane && Math.abs(pane.getBoundingClientRect().width - expected) < 2;
  }, n);
  const resize = async delta => {
    const box = await divider.boundingBox();
    assert.ok(box && box.width > 0);
    const x = box.x + box.width / 2, y = box.y + box.height / 2;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + delta, y, { steps: 10 });
    await page.mouse.up();
  };
  try {
    await page.addInitScript(() => localStorage.setItem("badpiggies-editor-left-panel-width", "430"));
    await page.goto(shell);
    await page.getByTestId("new-level").click();
    const canvas = page.locator("#editor-canvas.renderer-ready");
    await canvas.waitFor();
    const ref = await canvas.elementHandle();
    await waitWidth(260);
    const start = await width();
    await resize(64);
    await waitWidth(start + 64);
    await divider.dblclick();
    await waitWidth(start);
    await resize(52);
    await waitWidth(start + 52);
    assert.ok(await ref.evaluate(e => e.isConnected));
    await page.reload();
    await page.getByTestId("new-level").click();
    await waitWidth(start + 52);
    await page.setViewportSize({ width: 901, height: 740 });
    await canvas.waitFor();
    assert.ok((await canvas.boundingBox()).width >= 299, "Sidebars must leave space for editing");
    await page.setViewportSize({ width: 390, height: 844 });
    await pane.waitFor({ state: "detached" });
    await page.setViewportSize({ width: 1440, height: 900 });
    await waitWidth(start + 52);
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function addObjectAndExport(browser) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, locale: "en-US" });
  const button = name => page.getByRole("button", { name, exact: true });
  const object = name => page.getByRole("treeitem", { name, exact: true });
  const dialog = page.getByRole("dialog", { name: "Add Object" });
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  try {
    await page.goto(shell);
    await page.getByTestId("new-level").click();
    await page.getByTestId("add-object").click();
    await dialog.getByRole("textbox", { name: "Name:" }).fill("Hill 甲");
    await dialog.getByRole("textbox", { name: "Position X" }).fill("8.5");
    await button("Add Group").click();
    await dialog.waitFor({ state: "detached" });
    await object("Hill 甲").waitFor();
    await page.getByTestId("add-object").click();
    await dialog.getByRole("combobox", { name: "Data Type:" }).click();
    const terrain = dialog.getByRole("option", { name: "Terrain", exact: true });
    await expectCenteredHighlight(terrain, 42);
    await terrain.click();
    await button("Add Terrain").click();
    await dialog.waitFor({ state: "detached" });
    await object("e2dTerrainBase").waitFor();
    await button("File").click();
    const exportYaml = page.getByRole("menuitem", { name: "Export as YAML" });
    await expectCenteredHighlight(exportYaml, 40, 2);
    const download = page.waitForEvent("download");
    await exportYaml.click();
    const file = await download;
    assert.equal(file.suggestedFilename(), "Untitled 1.yaml");
    const data = await fs.readFile(await file.path());
    assert.match(data.toString(), /Hill 甲/);
    assert.match(data.toString(), /x: 8\.5/);
    assert.match(data.toString(), /e2dTerrainBase/);
    await button("File").click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Import YAML/ }).click();
    await (await chooser).setFiles({ name: file.suggestedFilename(), mimeType: "text/yaml", buffer: data });
    await page.getByRole("tab", { name: file.suggestedFilename(), selected: true }).waitFor();
    await object("Hill 甲").click();
    assert.equal(await page.getByRole("textbox", { name: "Position X" }).inputValue(), "8.5");
    await object("e2dTerrainBase").waitFor();
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function unityBundle(browser) {
  const page = await browser.newPage({ viewport: { width: 1320, height: 850 }, locale: "en-US" });
  const bundle = path.resolve(__dirname, "../../crates/core/tests/fixtures/v2.3.6/bundles/Episode_1_Levels.unity3d");
  const by = (role, name) => page.getByRole(role, { name, exact: true });
  const button = name => by("button", name);
  const dialog = by("dialog", "Entries");
  const camera = by("treeitem", "CameraSystem");
  const x = by("textbox", "Position X");
  const entry = "level_05_data.bytes";
  const errors = [];
  page.on("pageerror", error => errors.push(error.message));
  async function pick(action, file) {
    const chooser = page.waitForEvent("filechooser");
    await action.click();
    await (await chooser).setFiles(file);
    await dialog.waitFor();
  }
  async function extract() {
    await by("checkbox", entry).click();
    await button("Extract Selected").click();
    await dialog.waitFor({ state: "detached" });
    await camera.click();
  }
  try {
    await page.goto(shell);
    await pick(page.getByTestId("open-file"), bundle);
    assert.ok(await button("Extract Selected").isDisabled());
    await button("All").click();
    await page.getByText("45 / 45", { exact: true }).waitFor();
    await button("None").click();
    await page.getByText("0 / 45", { exact: true }).waitFor();
    await page.screenshot({ path: path.join(output, "shell-unity.png") });
    await extract();
    await x.fill("18.25");
    await x.press("Tab");
    await button("File").click();
    await pick(page.getByRole("menuitem", { name: /^Import to unity3d/ }), bundle);
    await by("radio", entry).click();
    const download = page.waitForEvent("download");
    await button("Replace and Export").click();
    const result = await download;
    assert.equal(result.suggestedFilename(), path.basename(bundle));
    const buffer = await fs.readFile(await result.path());
    await page.reload();
    await pick(page.getByTestId("open-file"), {
      name: result.suggestedFilename(), mimeType: "application/octet-stream", buffer,
    });
    await extract();
    assert.equal(await x.inputValue(), "18.25");
    await page.reload();
    await pick(page.getByTestId("open-file"), bundle);
    await button("All").click();
    await button("Extract Selected").click();
    await page.getByTestId("document-tab-44").waitFor();
    const tabs = page.locator("[data-testid^=document-tab-]");
    assert.equal(await tabs.count(), 45);
    await page.waitForFunction(() => {
      const selected = document.querySelector('[data-testid="document-tab-44"]');
      const plus = document.querySelector('[data-testid="new-tab"]');
      return selected.getBoundingClientRect().right <= plus.getBoundingClientRect().left;
    });
    await page.screenshot({ path: path.join(output, "shell-episode.png") });
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function saveKinds(browser) {
  const page = await browser.newPage({ viewport: { width: 1170, height: 760 }, locale: "en-US" });
  const by = (role, name) => page.getByRole(role, { name, exact: true });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  page.on("response", r => { if (r.status() >= 400) errors.push(r.status() + " " + r.url()); });
  async function open(name, buffer) {
    await page.goto(shell);
    const chooser = page.waitForEvent("filechooser");
    await page.getByTestId("open-file").click();
    await (await chooser).setFiles({ name, mimeType: "application/octet-stream", buffer });
    await by("tab", "Table").waitFor();
  }
  async function exportSave(name) {
    const download = page.waitForEvent("download");
    await page.getByTestId("export-save").click();
    const file = await download;
    assert.equal(file.suggestedFilename(), name);
    return fs.readFile(await file.path());
  }
  try {
    await open("Box.xml", Buffer.from([
      '<ContraptionDataset><ContraptionDatasetList>',
      '<ContraptionDatasetUnit x="0" y="1" partType="10" customPartIndex="0" rot="0" flipped="false" />',
      '<ContraptionDatasetUnit x="-2" y="3" partType="14" customPartIndex="0" rot="0" flipped="true" />',
      '</ContraptionDatasetList></ContraptionDataset>',
    ].join("")));
    const flipped = by("checkbox", "Flipped").first();
    await flipped.click();
    await by("tab", "Preview").click();
    await captureLevel(page.locator("#contraption-preview-canvas.renderer-ready"), "contraption.png");
    const buffer = await exportSave("Box.contraption");
    await openLevelFixture(page);
    const canvas = page.locator("#editor-canvas.renderer-ready");
    await canvas.waitFor();
    await by("button", "File").click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Open Save File/ }).click();
    await (await chooser).setFiles({ name: "Box.contraption", mimeType: "application/octet-stream", buffer });
    await by("tab", "Table").waitFor();
    const surfaces = page.locator("#editor-canvas, #contraption-preview-canvas");
    assert.equal(await surfaces.count(), 0, "A recycled save header must not retain the level canvas");
    assert.ok(await flipped.isChecked());
    await by("tab", "Preview").click();
    await page.locator("#contraption-preview-canvas.renderer-ready").waitFor();
    assert.equal(await surfaces.count(), 1);
    await by("tab", "Table").click();
    await flipped.waitFor();
    assert.equal(await surfaces.count(), 0, "Leaving preview must release its canvas");
    await by("tab", "Level_05_data.bytes").click();
    await canvas.waitFor();
    assert.equal(await surfaces.count(), 1, "Returning to the level should mount only one canvas");
    await by("tab", "Box.contraption").click();
    await flipped.waitFor();
    assert.equal(await surfaces.count(), 0);
    await open("Example.xml", Buffer.from(
      '<Achievements><Achievement id="example" progress="1" completed="false" synced="true" /></Achievements>'
    ));
    const completed = by("checkbox", "Completed");
    assert.ok(!(await completed.isChecked()));
    await completed.click();
    await open("Achievements.xml", await exportSave("Achievements.xml"));
    assert.ok(await completed.isChecked());
    assert.ok(await by("checkbox", "Synced").isChecked());
    assert.deepEqual(errors, []);
  } finally {
    await page.close();
  }
}

async function openLevelFixture(page) {
  await page.goto(shell);
  const chooser = page.waitForEvent("filechooser");
  await page.getByTestId("open-file").click();
  await (await chooser).setFiles(path.resolve(__dirname, "../../crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes"));
}

async function dragCenter(page, target, dx, dy) {
  const b = await target.boundingBox();
  assert.ok(b);
  const x = b.x + b.width / 2, y = b.y + b.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 8 });
  await page.mouse.up();
}

async function referenceAndTerrain(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 900 } });
  const id = name => page.getByTestId(name);
  const click = name => id(name).click();
  const image = id("reference-image");
  const expectBounds = (name, expected) => page.waitForFunction(({ name, expected }) => {
    const box = document.querySelector('[data-testid="' + name + '"]')?.getBoundingClientRect();
    return box && Object.entries(expected).every(([key, value]) => Math.abs(box[key] - value) < 1.5);
  }, { name, expected });
  try {
    await page.goto(shell);
    await click("new-level");
    await click("add-object");
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("combobox", { name: "Data Type:" }).click();
    await dialog.getByRole("option", { name: "Terrain", exact: true }).click();
    await dialog.getByRole("button", { name: "Add Terrain" }).click();
    await page.getByRole("treeitem", { name: "e2dTerrainBase" }).click();
    await page.locator("#editor-canvas.renderer-ready").waitFor();
    await click("toggle-references");
    const picker = page.waitForEvent("filechooser");
    await click("reference-add");
    await (await picker).setFiles(path.resolve(__dirname, "../../app/assets/ui/workshop.png"));
    await image.waitFor();
    const first = await image.boundingBox();
    await dragCenter(page, id("reference-move"), 30, -20);
    await expectBounds("reference-image", { x: first.x + 30, y: first.y - 20 });
    await page.keyboard.down("Shift");
    await dragCenter(page, id("reference-handle-se"), -60, -5);
    await page.keyboard.up("Shift");
    await page.waitForFunction(w =>
      document.querySelector('[data-testid="reference-image"]').getBoundingClientRect().width < w - 10,
    first.width);
    const resized = await image.boundingBox();
    assert.ok(Math.abs(resized.width / resized.height - first.width / first.height) < 0.02);
    await click("reference-lock");
    await id("reference-move").waitFor({ state: "detached" });
    assert.equal(await image.evaluate(el => {
      const r = el.getBoundingClientRect();
      return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2).id;
    }), "editor-canvas");
    await click("reference-visible");
    await image.waitFor({ state: "detached" });
    await click("reference-visible");
    await expectBounds("reference-image", resized);
    const ne = await id("terrain-handle-ne").boundingBox();
    const sw = await id("terrain-handle-sw").boundingBox();
    await dragCenter(page, id("terrain-handle-ne"), 32, -28);
    await expectBounds("terrain-handle-ne", { x: ne.x + 32, y: ne.y - 28 });
    await expectBounds("terrain-handle-sw", sw);
    await page.keyboard.press((process.platform === "darwin" ? "Meta" : "Control") + "+z");
    await expectBounds("terrain-handle-ne", ne);
    await expectBounds("reference-image", resized);
    await page.screenshot({ path: path.join(output, "shell-reference.png") });
    await page.getByRole("button", { name: "New Level", exact: true }).click();
    await image.waitFor({ state: "detached" });
  } finally {
    await page.close();
  }
}

async function cameraKeyframes(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 900 } });
  const id = name => page.getByTestId(name);
  const click = name => id(name).click();
  const bar = id("keyframe-bar");
  const count = text => bar.getByText(text).waitFor();
  const field = name => bar.getByRole("textbox", { name, exact: true });
  const menu = async () => page.getByRole("button", { name: "File", exact: true }).click();
  try {
    await openLevelFixture(page);
    const canvas = page.locator("#editor-canvas.renderer-ready");
    await canvas.waitFor();
    await click("toggle-keyframes");
    await count("1/3");
    await click("keyframe-next");
    await count("2/3");
    await click("guide-properties");
    const x = Number(await field("X").inputValue());
    const y = Number(await field("Y").inputValue());
    const size = Number(await field("Zoom").inputValue());
    const zoom = (await canvas.boundingBox()).height / (2 * size);
    await click("keyframe-focus");
    await page.getByText(new RegExp("^Zoom: " + zoom.toFixed(1) + "x")).waitFor();
    await dragCenter(page, canvas, 40, -22);
    await page.waitForFunction(({ x, y, zoom }) => {
      const value = axis => Number(document.querySelector('[data-testid="keyframe-bar"] input[aria-label="' + axis + '"]')?.value);
      return Math.abs((value("X") - x) * zoom - 40) < 1 && Math.abs((value("Y") - y) * zoom - 22) < 1;
    }, { x, y, zoom });
    await click("keyframe-add");
    await count("4/4");
    await click("keyframe-earlier");
    await count("3/4");
    await field("Time (s)").fill("7.5");
    await field("Time (s)").press("Tab");
    await count("5.0 s");
    await click("guide-properties");
    await click("keyframe-play");
    await id("stage-tools").waitFor({ state: "detached" });
    await count(/0\.[1-9] \/ 7\.5 s/);
    await click("keyframe-play");
    await id("stage-tools").waitFor();
    await page.getByText(new RegExp("^Zoom: " + zoom.toFixed(1) + "x")).waitFor();
    await menu();
    const download = page.waitForEvent("download");
    await page.getByRole("menuitem", { name: /^Export Level/ }).click();
    const buffer = await fs.readFile(await (await download).path());
    assert.match(buffer.toString(), /Array m_controlPoints\s+ArraySize size = 4/);
    assert.match(buffer.toString(), /Float m_animationTime = 7\.5/);
    await menu();
    const picker = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Open Level File/ }).click();
    await (await picker).setFiles({ name: "Roundtrip.bytes", mimeType: "application/octet-stream", buffer });
    await page.getByRole("tab", { name: "Roundtrip.bytes", selected: true }).waitFor();
    await count("1/4");
    await click("guide-properties");
    assert.equal(await field("Time (s)").inputValue(), "7.5");
    await click("keyframe-delete");
    await click("keyframe-delete");
    await count("1/2");
    assert.ok(await id("keyframe-play").isDisabled());
    await menu();
    await page.getByRole("menuitem", { name: /^Export Level/ }).click();
    await page.getByText(/needs at least 3 keyframes/).waitFor();
  } finally {
    await page.close();
  }
}

async function dropdownHighlights(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1280, height: 820 }, colorScheme: "dark" });
  const by = (role, name) => page.getByRole(role, { name, exact: true });
  try {
    await openLevelFixture(page);
    await by("treeitem", "GoalArea_01").click();
    const animation = by("combobox", "Goal Animation");
    await animation.click();
    const vanishing = by("option", "Vanishing");
    await expectCenteredHighlight(vanishing, 42);
    await vanishing.click();
    await animation.getByText("Vanishing", { exact: true }).waitFor();
    await animation.click();
    await page.getByRole("option", { name: "Vanishing", selected: true }).waitFor();
    await page.keyboard.press("Escape");
    await page.getByTestId("add-object").click();
    await by("combobox", "Search:").click();
    await page.getByTestId("prefab-search").locator("input").fill("TNT_Box");
    const match = page.getByRole("option", { name: /TNT_Box/ }).first();
    await expectCenteredHighlight(match, 36);
    await match.click();
    await by("combobox", "Search:").getByText(/TNT_Box/).waitFor();
  } finally {
    await page.close();
  }
}

async function viewportDrag(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 900 } });
  const by = (role, name) => page.getByRole(role, { name, exact: true });
  try {
    await openLevelFixture(page);
    await by("treeitem", "CameraSystem").click();
    const canvas = page.locator("#editor-canvas.renderer-ready");
    await canvas.waitFor();
    const rect = await canvas.boundingBox();
    const x = Math.round(rect.x + rect.width / 2), y = Math.round(rect.y + rect.height / 2);
    const startX = Number(await by("textbox", "Position X").inputValue());
    const startY = Number(await by("textbox", "Position Y").inputValue());
    await page.mouse.move(x, y);
    await page.getByText(`X ${startX.toFixed(2)} Y ${startY.toFixed(2)}`, { exact: true }).waitFor();
    const zoomText = await page.getByText(/^Zoom: [\d.]+x/).textContent();
    const zoom = Number(zoomText.match(/[\d.]+/)[0]);
    const expectCursor = name => page.waitForFunction(expected =>
      getComputedStyle(document.querySelector("#editor-canvas")).cursor === expected, name);
    const expectPosition = (dx, dy) => page.waitForFunction(({ startX, startY, zoom, dx, dy }) => {
      const value = axis => Number(document.querySelector(`input[aria-label="Position ${axis}"]`)?.value);
      return Math.abs((value("X") - startX) * zoom - dx) < 1
        && Math.abs((value("Y") - startY) * zoom + dy) < 1;
    }, { startX, startY, zoom, dx, dy });

    // Simulate the OS interrupting a drag. The preview must be discarded,
    // and the next drag must still start on the original object.
    await canvas.evaluate(el => el.addEventListener("gotpointercapture", e => {
      el.releasePointerCapture(e.pointerId);
    }, { once: true }));
    await page.mouse.down();
    await expectCursor("grabbing");
    await page.mouse.move(x + 60, y - 30, { steps: 4 });
    await expectCursor("default");
    await page.mouse.up();
    await expectPosition(0, 0);

    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 70, y - 35, { steps: 10 });
    await page.mouse.up();
    await expectPosition(70, -35);
    await page.keyboard.press((process.platform === "darwin" ? "Meta" : "Control") + "+z");
    await expectPosition(0, 0);

    await by("button", "Draw Terrain (P)").click();
    await page.mouse.move(x, y);
    await expectCursor("crosshair");
    await page.mouse.down({ button: "middle" });
    await expectCursor("grabbing");
    await page.mouse.up({ button: "middle" });
    await expectCursor("crosshair");
    await by("button", "Select (V)").click();
    await page.mouse.move(x, y);
    await expectCursor("default");

    let distance = 0;
    for (const gesture of ["Space", "right", "left", "middle"]) {
      if (gesture === "left") await by("button", "Pan (H)").click();
      const button = gesture === "Space" ? "left" : gesture;
      const idle = gesture === "left" || gesture === "middle" ? "grab" : "default";
      const dx = distance ? -100 : 100;
      await page.mouse.move(x, y);
      await expectCursor(idle);
      if (gesture === "Space") await page.keyboard.down("Space");
      await page.mouse.down({ button });
      // Let the worker process the press, then send motion and release together.
      await expectCursor("grabbing");
      if (gesture === "Space") await page.keyboard.up("Space");
      await page.mouse.move(x + dx, y - dx / 4);
      await page.mouse.up({ button });
      await expectCursor(idle);
      await page.mouse.move(x, y);
      distance += dx;
      await page.waitForFunction(({ startX, startY, distance, zoom }) => {
        const label = [...document.querySelectorAll("span")].find(e => /^X -?[\d.]+\s+Y /.test(e.textContent));
        if (!label) return false;
        const [, x, , y] = label.textContent.split(/\s+/);
        return Math.abs((startX - Number(x)) * zoom - distance) < 1
          && Math.abs((startY - Number(y)) * zoom - distance / 4) < 1;
      }, { startX, startY, distance, zoom });
      await expectPosition(0, 0);
    }
    assert.equal(await page.getByRole("menu").count(), 0);
    await page.mouse.click(x, y, { button: "right" });
    await expectCenteredHighlight(by("menuitem", "Fit to View"), 40, 2);
  } finally {
    await page.close();
  }
}

async function overrideHighlighting(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 1100 } });
  const by = (role, name) => page.getByRole(role, { name, exact: true });
  try {
    await page.goto(shell);
    const chooser = page.waitForEvent("filechooser");
    await page.getByTestId("open-file").click();
    await (await chooser).setFiles(path.join(__dirname, "fixtures/Override.yaml"));
    await by("treeitem", "TestObject").click();
    await by("button", "Visual Tree").click();
    await by("button", "Raw Text").click();
    await expectSyntaxColors(page, ["Float", "x", "1.5"]);
    await by("region", "Raw Text").scrollIntoViewIfNeeded();
    await page.locator("#editor-canvas.renderer-ready").waitFor();
    await page.screenshot({ path: path.join(output, "shell-override-syntax.png") });
    const editor = by("textbox", "Raw Text");
    await editor.focus();
    const mod = process.platform === "darwin" ? "Meta" : "Control";
    await page.keyboard.press(mod + "+a");
    await page.keyboard.insertText("Float 宽度 = -2.5");
    await expectSyntaxColors(page, ["Float", "宽度", "-2.5"]);
    await page.keyboard.press(mod + "+z");
    await expectSyntaxColors(page, ["Float", "x", "1.5"]);
  } finally {
    await page.close();
  }
}

async function largeXmlSearch(browser) {
  const page = await browser.newPage({ locale: "en-US", viewport: { width: 1440, height: 900 } });
  const button = name => page.getByRole("button", { name, exact: true });
  try {
    await page.goto(shell);
    await button("File").click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Import XML Save/ }).click();
    const lines = 10001;
    await (await chooser).setFiles({ name: "Progress.xml", mimeType: "application/xml",
      buffer: Buffer.from('<data><!--\n' + 'some text before token and after it\n'.repeat(lines) +
        '--><Int key="token" value="42" /></data>') });
    await page.getByRole("tab", { name: "Split", exact: true }).click();
    const editor = page.getByLabel("Text editor input", { exact: true });
    const mod = process.platform === "darwin" ? "Meta" : "Control";
    const find = page.getByPlaceholder("Find", { exact: true });
    await editor.focus();
    await page.keyboard.press(mod + "+f");
    await find.waitFor();
    await page.keyboard.press("Escape");
    await find.waitFor({ state: "detached" });
    await button("Find in document").click();
    await find.fill("token");
    await page.getByText("1/" + (lines + 1), { exact: true }).waitFor();
    await page.getByPlaceholder("Replace", { exact: true }).fill("coins");
    await button("Replace All").click();
    const hasKey = expected => page.waitForFunction(value => [...document.querySelectorAll("input")]
      .some(input => input.getAttribute("aria-label") === "Key" && input.value === value), expected);
    await hasKey("coins");
    await button("Close search").click();
    await editor.focus();
    await page.keyboard.press(mod + "+z");
    await hasKey("token");
  } finally {
    await page.close();
  }
}

async function mobileControls(browser) {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, locale: "en-US", colorScheme: "dark" });
  const button = name => page.getByRole("button", { name, exact: true });
  try {
    await page.goto(shell);
    if (process.env.LEVEL_FIXTURE) {
      const chooser = page.waitForEvent("filechooser");
      await page.getByTestId("open-file").click();
      await (await chooser).setFiles(path.resolve(process.env.LEVEL_FIXTURE));
      await captureLevel(page.locator("#editor-canvas.renderer-ready"), "mobile-level-canvas.png");
      await page.screenshot({ path: path.join(output, "shell-mobile-level.png") });
      await button("Draw Terrain (P)").click();
      await button("Rectangle").waitFor();
      await page.mouse.move(0, 0);
      await page.screenshot({ path: path.join(output, "mobile-draw.png") });
      await button("Select (V)").click();
    } else {
      await page.getByTestId("new-level").click();
    }
    await button(/^(Object List|对象列表)$/).click();
    await button(/^(Close object list|关闭对象列表)$/).click();
    await openCommands(page);
    const search = page.getByPlaceholder("Search commands");
    await search.waitFor();
    await page.screenshot({ path: path.join(output, "mobile-commands.png") });
    await search.fill("Grid");
    const grid = page.getByRole("option", { name: "Grid", exact: true });
    const checked = await grid.getAttribute("aria-checked");
    await grid.click();
    await page.getByTestId("open-commands").click();
    await search.fill("Grid");
    assert.notEqual(await grid.getAttribute("aria-checked"), checked, "Grid command must reflect the model");
  } finally {
    await page.close();
  }
}

async function saveTable(browser) {
  const file = {
    name: "Progress.xml", mimeType: "application/xml",
    buffer: await fs.readFile(path.join(__dirname, "fixtures/Progress.xml")),
  };
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, locale: "en-US", colorScheme: "dark" });
  try {
    await page.goto(shell);
    await page.getByRole("button", { name: "File", exact: true }).click();
    const importChooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Import XML Save/ }).click();
    await (await importChooser).setFiles(file);
    await page.getByRole("tab", { name: "Table", exact: true }).click();
    await page.waitForFunction(() => [...document.querySelectorAll("input")].some(i => i.value === "coins"));
    await page.mouse.move(0, 0);
    await page.screenshot({ path: path.join(output, "shell-save-table.png") });
    const duplicate = page.getByRole("button", { name: "Duplicate", exact: true });
    assert.ok(await duplicate.isDisabled());
    await page.getByRole("checkbox", { name: "Table 1", exact: true }).click();
    await duplicate.click();
    const keys = page.getByRole("textbox", { name: "Key", exact: true });
    await keys.nth(2).waitFor();
    const filter = page.getByPlaceholder(/Filter entries/i);
    await filter.fill("stars");
    await keys.nth(1).waitFor({ state: "detached" });
    assert.equal(await keys.inputValue(), "stars");
    assert.ok(await duplicate.isDisabled(), "Filtering must not keep a hidden selection");
    const selectAll = page.getByRole("checkbox", { name: "Select All", exact: true });
    await selectAll.click();
    assert.ok(await selectAll.isChecked());
    await selectAll.click();
    assert.ok(await duplicate.isDisabled());
    const value = page.getByRole("textbox", { name: "Value", exact: true });
    await value.fill("7");
    await value.press("Tab");
    await filter.clear();
    await page.getByRole("row", { name: /stars 7$/ }).waitFor();
    await keys.nth(2).waitFor();
    assert.equal(await page.getByRole("row", { name: /coins 42$/ }).count(), 2);
    const download = page.waitForEvent("download");
    await page.getByTestId("export-save").click();
    const encrypted = await download;
    assert.equal(encrypted.suggestedFilename(), "Progress.dat");
    const buffer = await fs.readFile(await encrypted.path());
    assert.ok(buffer.length > 0);
    await page.getByRole("button", { name: "File", exact: true }).click();
    const chooser = page.waitForEvent("filechooser");
    await page.getByRole("menuitem", { name: /^Open Save File/ }).click();
    await (await chooser).setFiles({ name: "Progress.dat", mimeType: "application/octet-stream", buffer });
    await page.getByRole("tab", { name: "Progress.dat", selected: true }).waitFor();
    await page.getByRole("row", { name: /stars 7$/ }).waitFor();
    await page.setViewportSize({ width: 390, height: 844 });
    await keys.first().waitFor();
    await page.waitForFunction(() => {
      const plus = document.querySelector('[data-testid="new-tab"]').getBoundingClientRect();
      const tabs = document.querySelectorAll('[data-testid^="document-tab-"]');
      return tabs.length === 2 && [...tabs].every(tab => {
        const bounds = tab.getBoundingClientRect();
        return bounds.left >= 0 && bounds.right <= plus.left;
      });
    });
    await page.screenshot({ path: path.join(output, "shell-mobile-save-table.png") });
    await page.getByRole("tab", { name: "Split", exact: true }).click();
    await page.getByLabel("Text editor input", { exact: true }).waitFor({ state: "attached" });
    await expectSyntaxColors(page, ["Int", "key", '"coins"']);
    await keys.first().click();
    await page.screenshot({ path: path.join(output, "shell-mobile-save-split.png") });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await page.emulateMedia({ colorScheme: "light" });
    await page.getByRole("tab", { name: "Raw XML", exact: true }).click();
    await expectSyntaxColors(page, ["Int", "key", '"stars"']);
  } finally {
    await page.close();
  }
}

async function startupRecovery(browser) {
  const page = await browser.newPage({ viewport: { width: 860, height: 640 }, colorScheme: "dark", locale: "en-US" });
  const errors = [];
  let attempts = 0, release;
  const hold = new Promise(resolve => { release = resolve; });
  page.on("pageerror", e => errors.push(e.message));
  await page.route("**/assets/locales/es-ES.toml", async route => {
    attempts++;
    if (attempts === 1) {
      await hold;
      return route.fulfill({ status: 404, body: "missing" });
    }
    if (attempts === 2) return route.abort("connectionreset");
    return route.continue();
  });
  try {
    await page.goto(shell);
    await page.getByRole("progressbar").waitFor();
    // The startup screen only contains its app icon. The host may decode the
    // embedded PNG via a blob URL instead of preserving the original data URI.
    await page.waitForFunction(() => document.images.length === 1 &&
      document.images[0].complete && document.images[0].naturalWidth > 0);
    await page.screenshot({ path: path.join(output, "shell-startup.png") });
    release();
    await page.getByText("Startup failed", { exact: true }).waitFor();
    assert.ok((await page.locator("body").innerText()).includes("locales/es-ES.toml: HTTP 404"));
    assert.equal(attempts, 1, "Permanent HTTP errors need user intervention");
    await page.getByRole("button", { name: "Retry" }).click();
    await page.getByTestId("empty-workspace").waitFor();
    assert.equal(attempts, 3, "Retry must recover from one dropped connection");
    assert.deepEqual(errors, []);
  } finally {
    release();
    await page.close();
  }
}

async function themePreference(browser) {
  const page = await browser.newPage({ viewport: { width: 1100, height: 760 }, locale: "en-US", colorScheme: "light" });
  const title = page.getByTestId("empty-workspace");
  async function stageIs(light) {
    await title.waitFor();
    // Sample the actual stage, clear of the prompt and controls.
    for (let i = 0; i < 10; i++) {
      const { data } = PNG.sync.read(await page.screenshot({ clip: { x: 150, y: 250, width: 1, height: 1 } }));
      if (light ? Math.min(...data.slice(0, 3)) > 220 : Math.max(...data.slice(0, 3)) < 50) return;
      await page.waitForTimeout(100);
    }
    throw new Error("Workspace did not paint the expected " + (light ? "light" : "dark") + " theme");
  }
  try {
    await page.addInitScript(() => localStorage.setItem("badpiggies-editor-theme", "dark"));
    await page.goto(shell);
    await stageIs(true);
    await page.emulateMedia({ colorScheme: "dark" });
    await stageIs(false);
    await page.getByRole("button", { name: "Settings", exact: true }).click();
    await page.getByRole("radio", { name: "Light", exact: true }).click();
    await page.getByRole("button", { name: "Close", exact: true }).click();
    await stageIs(true);
    await page.reload();
    await stageIs(true);
  } finally {
    await page.close();
  }
}

async function snapshots(browser) {
  for (const [name, viewport] of [["desktop", {width:1686,height:936}], ["mobile", {width:390,height:844}]]) {
    for (const colorScheme of ["dark", "light"]) {
      for (const settings of [false, true]) {
        const scene = name + (colorScheme === "light" ? "-light" : "") + (settings ? "-settings" : "");
        await snapshot(browser, "shell-" + scene, viewport, settings, colorScheme);
      }
    }
  }
}

(async () => {
  await fs.mkdir(output, { recursive: true });
  const scenarios = { snapshots, smoke, resizeWorkspace, addObjectAndExport, unityBundle, switchLanguage, applicationLogs, saveTable,
    saveKinds, dropdownHighlights, viewportDrag, referenceAndTerrain, cameraKeyframes, overrideHighlighting, largeXmlSearch, mobileControls, themePreference, startupRecovery };
  const selected = process.env.UI_CASES?.split(",") || Object.keys(scenarios);
  for (const name of selected) assert.ok(Object.hasOwn(scenarios, name), "Unknown scenario: " + name);
  const browser = await chromium.launch({ channel: "chrome", args: ["--enable-unsafe-webgpu"] });
  try {
    for (const name of selected) {
      console.log("Running " + name);
      await scenarios[name](browser);
    }
    console.log("Native Shell browser smoke passed. Screenshots: " + output);
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
