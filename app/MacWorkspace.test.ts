import { expect, open, test } from "nsh/test";

const fixture = (path: string) => new URL("../" + path, import.meta.url).href;
const output = "../target/ui-tests";
const workspace = "id:editor-workspace";

async function openWorkspace() {
  const app = await open(".");
  await app.setViewport(1440, 900);
  await app.waitFor(workspace);
  await app.waitFor("id:open-file");
  return app;
}

// Exercise the real AppKit drop path with the same fixtures as the browser tests.
test("AppKit opens Settings and a highlighted save", async () => {
  const app = await openWorkspace();
  expect(app.shows("id:objects-pane")).toBe(false);
  await app.screenshot(output + "/macos-workspace.png");
  await app.press("id:open-settings");
  await app.waitFor("LambdaEd1th");
  await app.screenshot(output + "/macos-settings.png");
  await app.press("id:close-preferences");
  await app.dropFiles(workspace, [fixture("scripts/ui-tests/fixtures/Progress.xml")]);
  await app.waitFor("Progress.xml");
  await app.waitFor("text:coins");
  expect(app.value("text:42")).toBe("42");
  expect(app.value("text:stars")).toBe("stars");
  await app.screenshot(output + "/macos-save-table.png");
  await app.press("label:/XML/");
  await app.waitFor("text:/<Int key=/");
  // spanStyle reads the first character. Use unique fragments of the same XML row.
  const fragments = ['Int key="coins"', 'key="coins"', '"coins"'];
  await app.waitUntil(() => {
    const colors = fragments.map(text => app.spanStyle("text:" + text).color);
    return new Set(colors).size === fragments.length;
  });
  await app.screenshot(output + "/macos-save-xml.png");
});

const canvas = "id:level-canvas-host";
const x = "id:properties-pane >> label:/ X$/ >> nth=0";
const y = "id:properties-pane >> label:/ Y$/ >> nth=0";

async function openLevelFixture() {
  const app = await openWorkspace();
  await app.dropFiles(workspace, [fixture("crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes")]);
  await app.waitFor("CameraSystem", { timeout: 30000 });
  return app;
}

async function openLevel() {
  const app = await openLevelFixture();
  await app.press("CameraSystem");
  await app.waitFor(x);
  await app.waitFor(y);
  return { app, startX: Number(app.value(x)), startY: Number(app.value(y)) };
}

test("AppKit imports, resizes and locks a reference", async () => {
  const app = await openWorkspace();
  await app.press("id:new-level");
  await app.waitFor(canvas);
  await app.dropFiles(workspace, [fixture("app/assets/ui/workshop.png")]);
  const handle = "id:reference-handle-se";
  await app.waitFor(handle);
  const width = app.layout("id:reference-image").width;
  await app.drag(handle, { x: -44, y: -12 });
  await app.waitUntil(() => Math.abs(app.layout("id:reference-image").width - width + 44) < 2);
  await app.press("id:reference-lock");
  expect(app.shows(handle)).toBe(false);
  await app.press("id:reference-visible");
  expect(app.shows("id:reference-image")).toBe(false);
});

test("AppKit records and previews camera keyframes", async () => {
  const app = await openLevelFixture();
  await app.press("id:toggle-keyframes");
  await app.waitFor("id:keyframe-bar >> text:/1\\/3/");
  await app.press("id:keyframe-add");
  await app.waitFor("id:keyframe-bar >> text:/4\\/4/");
  await app.screenshot(output + "/macos-keyframes.png");
  await app.press("id:keyframe-play");
  await app.waitUntil(() => !app.shows("id:stage-tools"));
  await app.press("id:keyframe-play");
  await app.waitFor("id:stage-tools");
});

test("AppKit drags an object past the press threshold", async () => {
  const { app, startX, startY } = await openLevel();
  await app.screenshot(output + "/macos-drag-before.png");
  await app.drag(canvas, { x: 70, y: -35 });
  // The fixture fits at 31.8 px/unit. Crossing NSH's press slop must not end the drag.
  await app.waitUntil(() =>
    Math.abs((Number(app.value(x)) - startX) * 31.8 - 70) < 1 &&
    Math.abs((Number(app.value(y)) - startY) * 31.8 - 35) < 1
  );
  await app.screenshot(output + "/macos-drag-after.png");
});

test("AppKit pans a textured level without moving the selection", async () => {
  const { app, startX, startY } = await openLevel();
  await app.press("label:/^.*\\(H\\)$/");
  await app.drag(canvas, { x: 70, y: -35 });
  await app.hover(canvas);
  await app.waitUntil(() => {
    const center = app.texts().find(text => /^X -?[\d.]+\s+Y /.test(text));
    if (!center) return false;
    const [, cx, , cy] = center.split(/\s+/);
    return Math.abs((startX - Number(cx)) * 31.8 - 70) < 1 &&
      Math.abs((startY - Number(cy)) * 31.8 - 35) < 1;
  });
  expect(Number(app.value(x))).toBe(startX);
  expect(Number(app.value(y))).toBe(startY);
  await app.waitFor("label:/^.*\\(P\\)$/");
  await app.press("label:/^.*\\(P\\)$/");
  await app.waitFor("id:stage-tools >> text:24");
  expect(app.layout("id:stage-tools").width).toBe(268);
  await app.screenshot(output + "/macos-level-tools.png");
  expect(app.shows("id:properties-pane >> text:CameraSystem")).toBe(true);
});
