import { test, expect } from "@playwright/test";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { join, resolve } from "node:path";
import { readFileSync, writeFileSync } from "node:fs";
const bin = resolve(
  process.env.FORMA_BIN ||
    "../target/release/forma" + (process.platform === "win32" ? ".exe" : ""),
);
test.use({ channel: process.env.STUDIO_BROWSER || undefined });
const moduleText =
  "module Orders {\n    operation send {\n        input { id: string }\n        output {}\n    }\n}\n";
async function session(page, info, run) {
  const cwd = info.outputPath("shop");
  execFileSync(bin, ["init", cwd]);
  const file = join(cwd, "model.form");
  writeFileSync(file, moduleText);
  const server = spawn(bin, ["studio", "--no-open"], {
    cwd,
    windowsHide: true,
  });
  try {
    const [line] = await once(
      createInterface({ input: server.stdout }),
      "line",
    );
    const url = new URL(line.split(/\s+/).pop());
    await page.goto(url.href);
    const click = (name) =>
      page.getByRole("button", { name, exact: true }).click();
    await run({
      cwd,
      file,
      url,
      click,
      read: () => readFileSync(file, "utf8"),
    });
  } finally {
    server.kill();
  }
}
test("source draft, undo, stale blocks and concurrent IDE edits", async ({
  page,
  request,
}, info) => {
  await session(page, info, async ({ cwd, file, url, click, read }) => {
    const post = (path, data) =>
      request.post(url.origin + "/api/" + path, {
        headers: { origin: url.origin, "x-forma-token": url.hash.slice(1) },
        data,
      });
    for (const level of ["logical", "deployment", "implementation"]) {
      const result = await (await post("check", { level })).json();
      const cli = JSON.parse(
        execFileSync(
          bin,
          ["check", join(cwd, "forma.toml"), "--level", level, "--json"],
          { encoding: "utf8" },
        ),
      );
      expect(result.diagnostics).toEqual(cli);
    }
    expect(
      (
        await post("plan", {
          revision: 1,
          sources: { [join(cwd, "forma.toml").replaceAll("\\", "/")]: "" },
        })
      ).status(),
    ).toBe(422);
    await click("Код");
    const editor = page.locator(".cm-content");
    const replace = async (text) => {
      await editor.click();
      await page.keyboard.press("Control+a");
      await page.keyboard.insertText(text);
    };
    const draft = moduleText + "entity Cart {}\n";
    await replace(draft);
    await expect(page.locator(".source-editor aside")).toContainText("Cart");
    await click("Отменить ввод");
    await expect(editor).not.toContainText("Cart");
    await click("Повторить ввод");
    await expect(editor).toContainText("Cart");
    await replace(draft + "module Broken {");
    await expect(page.locator(".source-editor aside")).toContainText(
      "Модель устарела",
    );
    await expect(page.locator(".source-editor aside")).toContainText("Cart");
    await expect(editor).toContainText("Broken");
    expect(read()).toBe(moduleText);
    await replace(draft);
    await click("Предпросмотр");
    const disk = moduleText + "entity Payment {}\n";
    writeFileSync(file, disk);
    await expect(page.locator(".code-area")).toContainText("Проект изменился", {
      timeout: 8000,
    });
    await expect(editor).toContainText("Cart");
    expect(read()).toBe(disk);
    await replace(disk + "entity Cart {}\n");
    page.once("dialog", (d) => d.accept());
    await page.getByRole("button", { name: /Сверить черновик/ }).click();
    await click("Предпросмотр");
    await click("Применить");
    await expect.poll(read).toContain("Cart");
    expect(read()).toContain("Payment");
    await click("Схема");
    await expect(page.locator("main:visible nav")).toContainText("Cart");
    writeFileSync(file, read() + "entity Receipt {}\n");
    await expect(page.locator("main:visible nav")).toContainText("Receipt", {
      timeout: 8000,
    });
  });
});
test("service placement, ownership, move and transport", async ({
  page,
}, info) => {
  await session(page, info, async ({ click, read }) => {
    await click("Сервисы");
    const save = async () => {
      await click("Предпросмотр");
      const checkbox = page.getByLabel("Подтверждаю риск несовместимости");
      await expect(
        page.getByRole("button", { name: "Применить", exact: true }),
      ).toBeVisible();
      if (await checkbox.isVisible()) await checkbox.check();
      await click("Применить");
      await expect(page.locator(".deployment h1")).toHaveText(
        "Размещение модулей",
      );
    };
    for (const name of ["checkout", "sales"]) {
      await click("Создать сервис");
      await page.getByLabel("Имя сервиса").fill(name);
      await page.getByLabel("Владелец").fill("core_team");
      await page.getByRole("checkbox", { name: /Orders/ }).check();
      await save();
      expect(read()).toContain("service " + name);
      expect(read().match(/implements Orders/g)).toHaveLength(1);
    }
    expect(read()).toMatch(
      /service sales \{\s+owner core_team\s+implements Orders/,
    );
    await click("Создать контракт");
    await page.getByLabel("Путь").fill("/send");
    await save();
    expect(read()).toContain('http POST "/send"');
    await page
      .locator(".deployment nav")
      .getByText(/Orders.send/)
      .click();
    await page.getByLabel("Протокол").selectOption("grpc");
    await page.getByLabel("Путь").fill("/shop.Orders/Send");
    await save();
    expect(read()).toContain('grpc "/shop.Orders/Send"');
    expect(read()).not.toContain("http POST");
    await click("Код");
    await click("Отменить изменение");
    await click("Предпросмотр");
    await expect(
      page.getByRole("button", { name: "Применить", exact: true }),
    ).toBeDisabled();
    await page.getByLabel("Подтверждаю риск несовместимости").check();
    await click("Применить");
    await expect.poll(read).toContain("http POST");
    await click("Повторить изменение");
    await click("Предпросмотр");
    await expect(
      page.getByRole("button", { name: "Применить", exact: true }),
    ).toBeDisabled();
    await page.getByLabel("Подтверждаю риск несовместимости").check();
    await click("Применить");
    await expect.poll(read).toContain("grpc");
  });
});

test("edit the shared source under schema, architecture, algorithms and services", async ({
  page,
}, info) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await session(page, info, async ({ click, read }) => {
    const inline = page.locator(".inline-host:visible");
    const editor = inline.locator(".cm-content");
    const replace = async (text) => {
      await editor.click();
      await page.keyboard.press("Control+a");
      await page.keyboard.insertText(text);
    };
    const apply = async () => {
      await inline.getByRole("button", { name: "Предпросмотр" }).click();
      await inline.getByRole("button", { name: "Применить" }).click();
      await expect(inline.locator(".review pre")).toHaveCount(0);
    };
    await click("Схема");
    await click("Исходник");
    const draft = moduleText + "entity Cart {}\n";
    await replace(draft);
    await click("Архитектура");
    await expect(editor).toContainText("Cart");
    await click("Развернуть в Код");
    await expect(page.locator(".source-editor .cm-content")).toContainText(
      "Cart",
    );
    await click("Алгоритмы");
    await click("Исходник");
    await click("Отменить ввод");
    await expect(editor).not.toContainText("Cart");
    await click("Повторить ввод");
    await expect(editor).toContainText("Cart");
    await replace(draft + "scenario submit {");
    await expect(inline.locator(".review")).toContainText("E001");
    expect(read()).toBe(moduleText);
    const scenario = draft + "scenario submit { call Orders.send }\n";
    await replace(scenario);
    await apply();
    await expect(page.locator(".builder h1")).toHaveText("submit");
    expect(read()).toContain("scenario submit");
    await click("Сервисы");
    await click("Исходник");
    await replace(
      scenario + "service delivery {\n owner core\n implements Orders\n}\n",
    );
    await apply();
    await expect(page.locator(".deployment article")).toContainText("delivery");
    await page
      .locator(".deployment nav")
      .getByText(/delivery/)
      .click();
    await expect(inline.locator(".cm-activeLine")).toContainText(
      "service delivery",
    );
    await replace(read().replace("owner core", "owner sales"));
    await apply();
    await expect(page.getByLabel("Владелец")).toHaveValue("sales");
    expect(read()).toContain("owner sales");
    await click("Схема");
    await expect(page.locator("main:visible nav")).toContainText("Cart");
    expect(errors).toEqual([]);
  });
});

test("jump to a linked scenario and keep mixed Markdown line endings", async ({
  page,
}, info) => {
  await session(page, info, async ({ cwd, click }) => {
    const markdown = join(cwd, "story.form.md");
    const story =
      "# Header\n\n~~~forma\nscenario submit {\n    call Orders.send\n}\n~~~\r\n";
    writeFileSync(markdown, story);
    const manifest = join(cwd, "forma.toml");
    writeFileSync(
      manifest,
      readFileSync(manifest, "utf8").replace(
        '"model.form"',
        '"model.form","story.form.md"',
      ),
    );
    await click("Обновить проект");
    await click("Алгоритмы");
    const panel = page.locator(".algorithms .inline-host");
    await expect(panel.locator(".cm-activeLine")).toContainText(
      "scenario submit",
    );
    await panel.locator(".cm-activeLine").click();
    await page.keyboard.press("End");
    await page.keyboard.insertText(" // note");
    await click("Предпросмотр");
    await click("Применить");
    await expect
      .poll(() => readFileSync(markdown, "utf8"))
      .toEqual(story.replace("submit {", "submit { // note"));
  });
});
