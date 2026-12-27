import { test, expect } from "@playwright/test";
import { spawn, execFileSync } from "node:child_process";
import { createInterface } from "node:readline";
import { once } from "node:events";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";

const bin = resolve(
  process.env.FORMA_BIN ||
    "../target/release/forma" + (process.platform === "win32" ? ".exe" : ""),
);
test.use({ channel: process.env.STUDIO_BROWSER || undefined });

test("edit a schema, cancel and reject stale changes", async ({
  page,
  request,
}, info) => {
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
      const consent = page.getByLabel("Разрешить несовместимые изменения");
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
    await expect(
      page.getByRole("cell", { exact: true, name: "id" }),
    ).toBeVisible();
    expect(read()).toBe("entity Order {\n    id: string\n}\n");
    execFileSync(bin, ["check"], { cwd });
    await page.reload();
    await expect(
      page.getByRole("cell", { exact: true, name: "string" }),
    ).toBeVisible();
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
    await expect(
      page.getByRole("cell", { exact: true, name: "amount" }),
    ).toBeVisible();
    expect(read()).toContain("// external");
    writeFileSync(file, "entity Broken {");
    await click("Обновить проект");
    await expect(page.locator(".output")).toContainText("E001");
    await expect(page.getByText("Создать сущность")).toHaveCount(0);
    await page.locator(".output button").first().click();
    await expect(page.locator(".highlight")).toBeVisible();
  } finally {
    server.kill();
  }
});

test("edit a linked schema in Markdown and check compatibility", async ({
  page,
}, info) => {
  const cwd = info.outputPath("linked");
  execFileSync(bin, ["init", cwd]);
  const model = join(cwd, "model.form");
  const md = join(cwd, "rules.md");
  const original =
    'entity Order { @json "id" id: string }\nentity Other { id: long }\nmodule Sales { operation load { input {} output { order: Order } } }\n';
  const prose =
    "Заказ Order.id\r\n\r\n~~~forma\r\nimport a { Order }\r\ninput { order: Order }\r\nlet id = :order.id // Order.id\r\n~~~\r\n";
  writeFileSync(model, original);
  writeFileSync(md, prose);
  writeFileSync(join(cwd, "extra.form"), "");
  writeFileSync(
    join(cwd, "forma.toml"),
    "[[packages]]\nname='a'\nversion='1'\nfiles=['model.form']\n[[packages]]\nname='b'\nversion='1'\nfiles=['extra.form','rules.md']",
  );
  execFileSync(bin, ["check"], { cwd });
  const server = spawn(bin, ["studio", "--no-open"], {
    cwd,
    windowsHide: true,
  });
  try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await once(lines, "line");
    await page.goto(line.split(/\s+/).pop());
    const button = (name) => page.getByRole("button", { name, exact: true });
    const click = (name) => button(name).click();
    const apply = async (breaking = false) => {
      await click("Предпросмотр");
      await expect(button("Применить")).toBeVisible();
      const consent = page.getByLabel("Разрешить несовместимые изменения");
      if (breaking) await expect(button("Применить")).toBeDisabled();
      if (await consent.isVisible()) await consent.check();
      await click("Применить");
      await expect(button("Применить")).toHaveCount(0);
    };
    await click("Order");
    await click("Зависимости id");
    await page
      .locator("aside .impact button")
      .filter({ hasText: "rules.md" })
      .first()
      .click();
    await expect(page.locator(".highlight")).toContainText(":order.id");
    await click("Удалить id");
    await click("Предпросмотр");
    await expect(page.getByRole("alert")).toContainText(/E\d{3}/);
    await expect(button("Применить")).toHaveCount(0);
    expect(readFileSync(model, "utf8")).toBe(original);
    await click("Переименовать id");
    await page.getByLabel("Новое имя").fill("key");
    await click("Предпросмотр");
    await expect(page.locator("pre")).toContainText(":order.key");
    await click("Отмена");
    expect(readFileSync(md, "utf8")).toBe(prose);
    await click("Переименовать id");
    await page.getByLabel("Новое имя").fill("key");
    await apply();
    await click("Переименовать");
    await page.getByLabel("Новое имя").fill("Purchase");
    await apply(true);
    expect(readFileSync(md, "utf8")).toBe(
      prose
        .replace(":order.id", ":order.key")
        .replace("{ Order }", "{ Purchase }")
        .replace(": Order", ": Purchase"),
    );
    expect(readFileSync(model, "utf8")).toBe(
      original
        .replaceAll("Order", "Purchase")
        .replace(" id: string", " key: string"),
    );
    await click("Создать сущность");
    await page.getByLabel("Пакет").selectOption("b");
    await page
      .getByRole("combobox", { name: "Файл" })
      .selectOption({ label: "rules.md" });
    await page.getByLabel("Имя сущности").fill("Cart");
    await page.locator("aside").getByText("Добавить поле").click();
    await page.getByLabel("Имя поля").fill("items");
    await page.getByLabel("Тип данных").selectOption("Other");
    await page.getByLabel("Список", { exact: true }).check();
    await page.getByLabel("Необязательное поле").check();
    await apply();
    expect(readFileSync(md, "utf8")).toContain("import a { Other }");
    expect(readFileSync(md, "utf8")).toContain("items: list[Other]?");
    await click("Изменить тип items");
    await expect(page.getByLabel("Тип данных")).toHaveValue("Other");
    await page.getByLabel("Тип данных").selectOption("decimal");
    await page.getByLabel("Вложенность списка").fill("2");
    await apply();
    expect(readFileSync(md, "utf8")).toContain("items: list[list[decimal]]?");
    await click("Удалить items");
    await apply();
    await click("Удалить");
    await apply();
    expect(readFileSync(md, "utf8")).not.toContain("entity Cart");
    execFileSync(bin, ["check"], { cwd });
  } finally {
    server.kill();
  }
});

test("strict mode blocks warnings and links to the proposed source", async ({
  page,
  request,
}, info) => {
  const cwd = info.outputPath("strict");
  execFileSync(bin, ["init", cwd]);
  const file = join(cwd, "model.form");
  const before = "entity Order {\n}\nmodule Sales { operation load }\n";
  writeFileSync(file, before);
  const server = spawn(bin, ["studio", "--strict", "--no-open"], {
    cwd,
    windowsHide: true,
  });
  try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await once(lines, "line");
    const url = new URL(line.split(/\s+/).pop());
    await page.goto(url.href);
    await page.getByRole("button", { name: "Добавить поле" }).click();
    await page.getByLabel("Имя поля").fill("id");
    const response = page.waitForResponse(url.origin + "/api/plan");
    await page.getByRole("button", { name: "Предпросмотр" }).click();
    const { id } = await (await response).json();
    await expect(
      page.getByRole("button", { name: "Применить" }),
    ).toBeDisabled();
    await page.getByRole("button", { name: /Диагностика/ }).click();
    await page.getByRole("button", { name: /W401/ }).click();
    await expect(page.locator(".highlight")).toContainText("operation load");
    await expect(page.locator("pre")).toContainText("id: string");
    const denied = await request.post(url.origin + "/api/apply", {
      headers: { origin: url.origin, "x-forma-token": url.hash.slice(1) },
      data: { id, allow_breaking: true },
    });
    expect(denied.status()).toBe(422);
    expect(readFileSync(file, "utf8")).toEqual(before);
  } finally {
    server.kill();
  }
});
