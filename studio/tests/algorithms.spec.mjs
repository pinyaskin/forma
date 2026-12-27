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
async function studio(page, cwd, run) {
  const server = spawn(bin, ["studio", "--no-open"], {
    cwd,
    windowsHide: true,
  });
  try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await once(lines, "line");
    await page.goto(line.split(/\s+/).pop());
    const button = (name, area = page) =>
      area.getByRole("button", { name, exact: true });
    const click = (name, area) => button(name, area).click({ timeout: 4500 });
    const field = (name) =>
      page.getByRole(
        ["Сохранить в", "Имя сценария"].includes(name) ? "textbox" : "combobox",
        { name, exact: true },
      );
    const add = async (kind, area = page.locator(".builder>.steps")) => {
      await area.locator(":scope > .drop").click({ timeout: 4000 });
      await field("Действие").selectOption(kind);
    };
    const invoke = async (operation, result, area) => {
      await add("call", area);
      await field("Вызвать операцию").selectOption(operation);
      await field("Сохранить в").fill(result);
      await click("Вставить шаг");
    };
    await click("Алгоритмы");
    await run({ click, button, field, add, invoke });
    execFileSync(bin, ["check"], { cwd });
  } finally {
    server.kill();
  }
}

test("own_transfer with compiler suggestions, branch moves, diagrams and export", async ({
  page,
}, info) => {
  const cwd = info.outputPath("bank");
  execFileSync(bin, ["init", cwd]);
  const source = join(cwd, "model.form");
  const modules = readFileSync("../examples/logical/modules.form", "utf8");
  writeFileSync(source, modules);
  await studio(page, cwd, async ({ click, field, invoke, add }) => {
    await field("Имя сценария").fill("own_transfer");
    await field("Операция").selectOption("bank.Transfers.create");
    await click("Создать черновик");
    await invoke("bank.Antifraud.check", "verdict");
    await add("match");
    await field("Поле выбора").selectOption("verdict.decision");
    await click("Вставить шаг");
    const arm = (v) => page.locator('[data-arm="' + v + '"]');
    await invoke(
      "bank.Ledger.transfer",
      "posting",
      arm("rejected").locator(".steps"),
    );
    await click("Перенести шаг 1", arm("rejected"));
    await click("Перенести сюда", arm("approved"));
    await expect(arm("approved")).toContainText("Ledger.transfer");
    await click("Выше 2");
    await expect(page.getByRole("alert")).toContainText("verdict");
    await click("Назад");
    await page.screenshot({ path: info.outputPath("algorithm.png") });
    await click("Предпросмотр");
    await expect(page.locator(".builder pre")).toContainText(
      "match :verdict.decision",
    );
    expect(readFileSync(source, "utf8")).toEqual(modules);
    await click("Применить");
    await expect(page.locator(".builder h1")).toHaveText("own_transfer");
    await expect(page.locator(".builder .tabs")).toContainText("Sequence");
    await page.reload();
    await click("Алгоритмы");
    await expect(arm("approved")).toContainText("posting");
    await expect(arm("rejected")).not.toContainText("posting");
    await click("Forma");
    await expect(page.locator(".builder pre")).toContainText(
      "let posting = Ledger.transfer(:order)",
    );
    await page
      .context()
      .grantPermissions(["clipboard-read", "clipboard-write"]);
    await click("Копировать Forma");
    await expect
      .poll(() => page.evaluate(() => navigator.clipboard.readText()))
      .toContain("scenario own_transfer");
    for (const mode of ["Sequence", "Flowchart"]) {
      await click(mode);
      await expect
        .poll(() =>
          page
            .locator(".diagram img")
            .evaluateAll((images) => images[0]?.naturalWidth ?? 0),
        )
        .toBeGreaterThan(0);
      const download = page.waitForEvent("download");
      await click("Скачать Markdown");
      expect(readFileSync(await (await download).path(), "utf8")).toContain(
        mode === "Sequence" ? "sequenceDiagram" : "flowchart",
      );
    }
  });
});

test("Booking.save, return, insert, remove, let and read-only source", async ({
  page,
}, info) => {
  const cwd = info.outputPath("booking");
  execFileSync(bin, ["init", cwd]);
  const trace = readFileSync("../examples/trace.form", "utf8").replaceAll(
    "\r\n",
    "\n",
  );
  const source = join(cwd, "model.form");
  writeFileSync(
    source,
    trace.split("implement Booking.save")[0].trimEnd() + "\n",
  );
  await studio(page, cwd, async ({ click, field, invoke, add }) => {
    await expect(page.locator('.step[data-kind="original"]')).toContainText(
      "Slot {}",
    );
    await click("Новый алгоритм");
    await field("Вид").selectOption({ label: "Реализация" });
    await field("Операция").selectOption("booking.Booking.save");
    await click("Создать черновик");
    await add("when");
    await field("Значение · Условие").selectOption("id");
    await click("Вставить шаг");
    const arm = page.locator(".arm");
    await invoke("booking.Db.replace", "changed", arm.locator(".steps"));
    await add("return", arm.locator(".steps"));
    await click("Вставить шаг");
    await invoke("booking.Db.insert", "created");
    await click(
      "Вставить перед 2",
      page.locator(".builder>.steps>.step").nth(1),
    );
    await field("Действие").selectOption("let");
    await expect(page.getByText("Тип результата · long")).toBeVisible();
    await field("Сохранить в").fill("copy");
    await click("Вставить шаг");
    await click("Удалить шаг 2", page.locator(".builder>.steps>.step").nth(1));
    await click("Предпросмотр");
    await click("Применить");
    await expect
      .poll(() => readFileSync(source, "utf8").trim())
      .toEqual(trace.trim());
    await page.reload();
    await click("Алгоритмы");
    await click("booking.Booking.save");
    await expect(arm).toContainText("Db.replace");
    await expect(arm).toContainText("Возврат");
  });
});
