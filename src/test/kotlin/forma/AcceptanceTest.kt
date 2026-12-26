package forma

import com.google.gson.JsonParser
import org.junit.jupiter.api.Assertions.*
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.io.ByteArrayOutputStream
import java.io.PrintStream
import java.nio.file.Path
import kotlin.io.path.*

class AcceptanceTest {
    private fun example(name: String) = Path.of("examples/$name.form.md").readText()
    private val income = example("income")
    private val groups = example("account-groups")
    private fun md(text: String) = compile("пример.form.md", text)
    private fun raw(text: String) = compile("test.form", text.trimIndent())
    private val Document.codes get() = diagnostics.map { it.code }
    private fun assertCode(code: String, doc: Document) =
        assertTrue(code in doc.codes, doc.diagnostics.toString())

    @Test fun originals() {
        assertEquals(emptyList<String>(), md(income).codes)
        assertEquals(listOf("W303", "W301", "W302", "W303"), md(groups).codes)
        val doc = md(groups)
        assertEquals(64, doc.diagnostics.single { it.code == "W302" }.related.single().line)
        assertEquals(listOf(":closed"), doc.index.conditions.values.first().map { it.source() })
        assertTrue(doc.index.conditions.values.last().isEmpty())
    }

    @Test fun editAndRepair() {
        val edited = md(example("income-edited"))
        val warning = edited.diagnostics.single()
        assertEquals("W210", warning.code)
        assertEquals(19 to 55, warning.line to warning.column)
        assertEquals(Pos(edited.file, 11, 36), warning.related.single())
        assertEquals(listOf("Изменено let eligible -309", "Зависимые правила incomes, income"),
            diff(md(income), edited))
        val fixed = md(example("income-fixed"))
        assertTrue(fixed.diagnostics.isEmpty())
        assertFalse(fixed.render().contains("309"))
        assertEquals(listOf("Изменено let incomes -309", "Зависимые правила income"), diff(edited, fixed))
    }

    @Test fun unreachable() {
        assertEquals(listOf("W211"), md(income.replace("101, 230, 309", "101")).codes)
    }

    @Test fun nominalArguments() {
        val wrong = groups.replace("let accounts =", "let local_id = :other\n    let accounts =")
            .replace("client_id from principal", "client_id from principal\n        other: account_id")
            .replace("fetch_accounts(:client_id)", "fetch_accounts(:local_id)")
        assertCode("E201", md(wrong))
        assertCode("E201", raw("""
            type aa = long
            type bb = long
            input {
                a: list[aa]
                b: list[bb]
            }
            let c = :a except :b
        """))
    }

    @Test fun unknownNames() {
        for ((text, line) in listOf(groups.replace(":accounts.id", ":accounts.ix") to 58,
            groups.replace("fetch_accounts(", "fetch_account(") to 56)) {
            val error = md(text).diagnostics.single { it.code == "E101" }
            assertEquals(line, error.line)
            assertTrue(text.lines()[line - 1].substring(error.column - 1).startsWith(
                if (line == 58) "ix" else "fetch_account"))
        }
    }

    @Test fun nestedLists() {
        val msg = md(groups.replace(".flatten", "")).diagnostics.first { it.code == "E201" }.message
        assertTrue("list[list[account_id]]" in msg && "list[account_id]" in msg)
    }

    @Test fun references() {
        val text = "eligible :eligible\n\n" + income.replace("let income =", """
            let second = :eligible // :eligible
            let income =""".trimIndent())
        assertEquals(listOf(21, 22), md(text).index.refs("eligible").map { it.line })
        assertEquals(2, md(text.replace("let eligible", "let renamed")).codes.count { it == "E101" })
        assertEquals(listOf(56, 57, 64), md(groups).index.refs("fetch_groups.client_id").map { it.line })
        assertEquals(listOf(87), md(groups).index.refs("update_groups.client_id").map { it.line })
    }

    @Test fun snapshots() {
        for (name in listOf("account-groups", "income")) {
            val expected = Path.of("src/test/resources/$name.md").readBytes()
            repeat(2) { assertArrayEquals(expected, md(example(name)).render().toByteArray()) }
        }
        val prose = "Пример\r\n````md\r\n```forma\r\n!\r\n```\r\n````\r\n" +
            "> ```forma\n> !\n> ```\n\n- пункт\n\n  ```forma\n  !\n  ```\n\n"
        assertEquals(prose, md(prose).render())
        assertEquals(prose + "\nконец", md(prose + "~~~~forma\n~~~~~\nконец").render())
        assertTrue(md(prose + income).render().startsWith(prose))
        assertCode("E001", md("~~~forma\n~~~".replaceFirst("~~~", "~~~~")))
    }

    @Test fun formattingDoesNotChangeDiff() {
        val formatted = income.replace("101, 230, 309]", "309,101,230] // заметка").replace("let ", " let  ")
        assertTrue(diff(md(income), md(formatted)).isEmpty())
        assertEquals(listOf("Изменён текст Markdown"), diff(md(income), md("# Заголовок\n$income")))
    }

    @Test fun unconditionalWrite() {
        val line = groups.lines()[63].trim()
        val moved = groups.replace("        $line\n    }", "    }\n    $line")
        val doc = md(moved)
        assertTrue("без условия" in doc.diagnostics.single { it.code == "W301" }.message)
        assertTrue("\n5. Обновить" in doc.render())
        assertEquals(listOf("Изменено contract fetch_groups"), diff(md(groups), doc))
    }

    @Test fun responsePaths() {
        val text = md(groups).render()
        assertTrue("\n5. Вернуть HTTP 200" in text)
        val post = text.substringAfter("## Обновление групп")
        assertTrue(post.indexOf("HTTP 400") in 1 until post.indexOf("2. Обновить"))
        assertTrue("HTTP 204 и завершить" in post)
        assertFalse("fetch-accounts" in post)
    }

    @Test fun fileSafety(@TempDir dir: Path) {
        val source = dir.resolve("broken.form.md")
        val output = dir.resolve("result.md")
        val bad = "```forma\nlet a =\n```"
        source.writeText(bad)
        output.writeText("старый")
        val args = listOf("render", source.toString(), "-o")
        val sink = PrintStream(ByteArrayOutputStream())
        assertEquals(1, cli(args + output.toString(), sink, sink))
        assertEquals("старый", output.readText())
        assertEquals(bad, source.readText())
        source.writeText(income)
        assertEquals(2, cli(args + source.toString(), sink, sink))
        assertEquals(income, source.readText())
        assertEquals(0, cli(args + output.toString(), sink, sink))
        assertEquals(md(income).render(), output.readText())
    }

    @Test fun genericNames() {
        val doc = md(groups.replace("account", "thing").replace("analytics_groups", "storage")
            .replace("Название группы", "А | Б `тест`"))
        assertEquals(md(groups).codes, doc.codes)
        assertTrue("А \\| Б \\`тест\\`" in doc.render())
        assertTrue("storage.groups" in doc.render())
    }

    @Test fun jsonAndStrict() {
        val bytes = ByteArrayOutputStream()
        val out = PrintStream(bytes)
        val args = listOf("check", "examples/income-edited.form.md", "--json")
        assertEquals(1, cli(args + "--strict", out, System.err))
        val d = JsonParser.parseString(bytes.toString(Charsets.UTF_8)).asJsonArray.single().asJsonObject
        assertEquals("W210", d["code"].asString)
        assertEquals(11, d["related"].asJsonArray.single().asJsonObject["line"].asInt)
        assertEquals(0, cli(args, out, out))
        assertEquals(2, cli(listOf("check", "missing.form"), out, out))
        assertEquals(2, cli(listOf("unknown"), out, out))
    }
}
