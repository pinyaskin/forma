import { test, expect } from "@playwright/test";
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
import { once } from "node:events";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";

test.use({ channel: process.env.STUDIO_BROWSER || undefined });

test("edit a schema, cancel and reject stale changes", async ({
  page,
  request,
}, info) => {
  const bin = resolve(
    process.env.FORMA_BIN ||
      "../target/release/forma" + (process.platform === "win32" ? ".exe" : ""),
  );
  const cwd = info.outputPath("shop");
  execFileSync(bin, ["init", cwd]);
  const file = join(cwd, "model.form");
  const read = () => readFileSync(file, "utf8");
  // The release must serve the editor without invoking Node or a dev server.
  const server = spawn(bin, ["studio", "--no-open"], {
    cwd,
    env: { ...process.env, PATH: "" },
    windowsHide: true,
  });
  try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await once(lines, "line");
    const url = new URL(line.split(/\s+/).pop());
    const headers = { "x-forma-token": url.hash.slice(1) };
    expect((await request.get(url.origin + "/api/project")).status()).toBe(403);
    expect(
      (
        await request.post(url.origin + "/api/check", {
          headers: { ...headers, origin: "https://example.org" },
        })
      ).status(),
    ).toBe(403);
    const post = (path, data) =>
      request.post(url.origin + "/api/" + path, {
        headers: { ...headers, origin: url.origin },
        data,
      });
    expect(
      (
        await post("plan", {
          revision: 1,
          batch: {
            version: 1,
            commands: [
              { kind: "add_entity", name: "Order", file: "../other.form" },
            ],
          },
        })
      ).status(),
    ).toBe(400);
    await page.goto(url.href);
    const click = (name) =>
      page.getByRole("button", { name, exact: true }).click();
    const draft = async (kind, name) => {
      await click(kind === "сущности" ? "Создать сущность" : "Добавить поле");
      await page.getByLabel("Имя " + kind).fill(name);
      await click("Предпросмотр");
      await expect(page.getByText("Применить", { exact: true })).toBeVisible();
    };
    const save = async () => {
      const consent = page.getByRole("checkbox");
      if (await consent.isVisible()) await consent.check();
      await click("Применить");
    };
    await draft("сущности", "Order");
    await expect(page.locator("pre")).toContainText("+entity Order");
    expect(read()).toBe("");
    await click("Отмена");
    expect(read()).toBe("");
    await draft("сущности", "Order");
    await save();
    await expect(page.locator("h1")).toHaveText("Order");
    await draft("поля", "id");
    expect(read()).not.toContain("id:");
    await save();
    await expect(page.getByRole("cell", { name: "id" })).toBeVisible();
    expect(read()).toBe("entity Order {\n    id: string\n}\n");
    execFileSync(bin, ["check"], { cwd });
    await page.reload();
    await expect(page.getByRole("cell", { name: "string" })).toBeVisible();
    await page.screenshot({ path: info.outputPath("schema.png") });
    await draft("поля", "amount");
    const external = read() + "// external\n";
    writeFileSync(file, external);
    await save();
    await expect(page.getByRole("alert")).toContainText("Обновите проект");
    expect(read()).toBe(external);
    await click("Обновить проект");
    await expect(page.locator("pre")).toContainText("// external");
    await expect(page.getByLabel("Имя поля")).toHaveValue("amount");
    await click("Предпросмотр");
    await expect(page.locator("pre")).toContainText("amount: string");
    await save();
    await expect(page.getByRole("cell", { name: "amount" })).toBeVisible();
    expect(read()).toContain("// external");
    writeFileSync(file, "entity Broken {");
    await click("Обновить проект");
    await expect(page.locator(".output")).toContainText("E001");
    await expect(page.getByText("Создать сущность")).toHaveCount(0);
  } finally {
    server.kill();
  }
});
