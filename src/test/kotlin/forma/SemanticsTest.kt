package forma

import org.junit.jupiter.api.Assertions.*
import org.junit.jupiter.api.Test

class SemanticsTest {
    private fun parse(text: String) = compile("данные.form", text.trimIndent())
    private fun codes(text: String) = parse(text).diagnostics.map { it.code }
    private fun error(code: String, text: String) {
        val doc = parse(text)
        assertTrue(doc.diagnostics.any { it.code == code }, "$text\n${doc.diagnostics}")
    }

    @Test fun typesAndScopes() {
        error("E102", "type a = b\nentity b { self: list[a] }")
        error("E102", "input { a: long }\nlet a = :a")
        error("E102", "input { a: long }\ninput { b: long }")
        error("E101", "let a = :b\ninput { b: long }")
        error("E101", """
            input { a: long }
            contract c {
                http GET "/"
                input { b: long }
                response 200 { body = :a }
            }
        """)
        assertTrue(parse("input { x: x }\nlet a = :x\ntype x = long").valid)
    }

    @Test fun predicates() {
        val base = """
            entity row {
                a: long
                b: bool
            }
            input { rows: list[row] }
            let one = :rows where a in [1, 2, 3]
            let two = :one where b = true
            let three = :two where a != 1
        """.trimIndent()
        assertEquals(listOf("W210"), codes("$base\nlet four = :three where a in [1, 2]"))
        assertEquals(listOf("W211"), codes("$base\nlet four = :three where b != true"))
        assertEquals(listOf("W211"), codes("$base\nlet four = :three where a = 1"))
        assertTrue(codes("$base\nlet four = :rows where a != 2\nlet five = :four where a = 2").isEmpty())
        error("E201", "$base\nlet four = :three where b = 0")
        error("E202", "$base\nlet four = :rows where a = 9223372036854775808")
    }

    @Test fun unicodeAndEscapes() {
        val base = """
            type small = string { length <= 1 }
            entity row { a: small }
            input { rows: list[row] }
            let one = :rows where a = "🍏"
        """.trimIndent()
        assertTrue(parse(base).valid)
        error("E202", base.replace("🍏", "яб"))
        error("E001", base.replace("🍏", "\\q"))
        val last = "let two = :one where a in [\"🍏\", \"я\"]"
        val d = parse("$base\n$last").diagnostics.single()
        assertEquals("W210", d.code)
        assertEquals(last.codePointCount(0, last.indexOf("\"я")) + 1, d.column)
        assertTrue(parse("""entity row { @title "a//b\"c" name: string }""").render().contains("a//b\"c"))
    }

    @Test fun math() {
        val base = "input {\na: decimal\nb: long\nc: list[decimal]\n}\n"
        assertTrue(parse(base + "let x = sum :c\nlet y = :x - :a\nlet z = :y + :a").valid)
        error("E201", base + "let x = sum :a")
        error("E201", base + "let x = :a + :b")
        error("E201", "type id = long\ninput { ids: list[id] }\nlet x = sum :ids")
        error("E201", base + "let x = :c.flatten")
    }

    @Test fun schemaAndWrites() {
        val base = """
            resource db: postgres {
                table items {
                    key primary key varchar(8): key
                    data jsonb: long
                }
            }
            type key = string { length <= 8 }
            contract save {
                http POST "/"
                input { k: key }
                let n = select data from items where key = :k
                update items set data = :n where key = :k
                response 200 { body = :n }
            }
        """.trimIndent()
        assertEquals(listOf("W303"), codes(base))
        error("E202", base.replace("varchar(8)", "varchar(7)"))
        error("E202", base.replace("primary key ", ""))
        error("E202", base.replace("where key", "where data"))
        error("E201", base.replace("set data = :n", "set data = :k"))
        error("E202", base.replace("response 200", "response 204"))
        error("E202", base.replace("response 200", "response 600"))
        error("E202", base.replace("response 200", "when invalid input { response 400 }\nresponse 200"))
    }

    @Test fun loops() {
        val base = """
            entity item { xs: list[long] }
            contract save {
                http POST "/"
                input {
                    items: list[item]
                    ids: list[long]
                }
                let local = :items
                for each x in :local { remove :ids from :x.xs }
                response 200 { body = :local }
            }
        """.trimIndent()
        assertTrue(parse(base).valid)
        error("E202", base.replace("in :local", "in :items"))
        error("E101", base.replace("body = :local", "body = :x"))
        error("E102", base.replace("each x ", "each ids "))
        error("E202", base.replace("for each x in :local { remove :ids from :x.xs }", "remove :ids from :ids"))
    }

    @Test fun endpoints() {
        val base = """
            input { arg: long }
            let result = find(:arg).value
            resource api: rest {
                GET "/a" as find {
                    input { n: long }
                    response 200 { value: string }
                }
            }
        """.trimIndent()
        assertTrue("GET /a" in parse(base).render())
        error("E202", base.replace("find(:arg)", "find()"))
        error("E201", base.replace("arg: long", "arg: decimal"))
        error("E101", base.replace(".value", ".missing"))
    }

    @Test fun fencesAndSyntax() {
        error("E202", "remove :ids from :item.values")
        for (s in listOf("input {}", "input { x: long y: long }", "let x = :a\nunknown",
                "type a = long ?","let x = sum\n:a", "input { A: string }")) error("E001", s)
        assertFalse(compile("a.md", "~~~forma\ninput {\n~~~\n~~~forma\nx: long }\n~~~").valid)
        val prose = "# Проза\r\n\r\n~~~forma ignored\r\ninvalid\r\n~~~\r\n"
        assertEquals(prose, compile("a.md", prose).render())
    }

    @Test fun contractDiff() {
        val base = """
            entity row { value: long }
            contract get_rows {
                http GET "/"
                input { rows: list[row] }
                when :rows is not empty {
                    let subset = :rows where value in [1, 2]
                }
                response 204
            }
        """.trimIndent()
        assertEquals(listOf("Изменено contract get_rows", "  let subset -1 +3"),
            diff(parse(base), parse(base.replace("[1, 2]", "[3, 2]"))))
        assertTrue(diff(parse(base), parse(base.replace("[1, 2]", "[2, 1, 1]"))).isEmpty())
    }

    @Test fun inputDiffAndRename() {
        val base = "input { x: long }\nlet y = :x\nlet z = :y"
        assertTrue("Зависимые правила y, z" in diff(parse(base), parse(base.replace("long", "decimal"))))
        assertEquals(listOf("Удалено let z", "Добавлено let result"),
            diff(parse(base), parse(base.replace("let z", "let result"))))
    }
}
