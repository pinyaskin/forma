package forma

internal class Syntax(val at: Token, expected: String) :
    Exception("Ожидалось $expected, получено «${if (at.text == "\n") "конец строки" else at.text}»")
internal class Misplaced(val at: Token, message: String) : Exception(message)

private val stringToken = Regex(""""(?:[^"\\\x00-\x1f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"""")
private val number = Regex("-?[0-9]+(?:\\.[0-9]+)?")
private val word = Regex("[A-Za-z_][A-Za-z_0-9]*")
private val identifier = Regex("[a-z][a-z0-9_]*")
private val integer = Regex("-?[0-9]+")

internal fun lex(file: String, lines: List<String>, first: Int, end: Int) = buildList {
    for (i in first until end) {
        val line = lines[i]
        var j = 0
        var column = 1
        while (j < line.length) {
            if (line.startsWith("//", j)) break
            val raw = when {
                line.startsWith("!=", j) || line.startsWith("<=", j) -> line.substring(j, j + 2)
                line.startsWith("@title", j) -> "@title"
                else -> stringToken.matchAt(line, j)?.value ?: word.matchAt(line, j)?.value
                    ?: number.matchAt(line, j)?.value ?: line[j].toString()
            }
            if (raw.isNotBlank()) add(Token(raw, Pos(file, i + 1, column)))
            column += raw.codePointCount(0, raw.length)
            j += raw.length
        }
        add(Token("\n", Pos(file, i + 1, column)))
    }
    add(Token("конец блока", Pos(file, end + 1, 1)))
}

internal class FormaParser(private val tokens: List<Token>) {
    private var i = 0
    private val t get() = tokens[i]
    private fun take() = tokens[i++]
    private fun fail(expected: String): Nothing = throw Syntax(t, expected)
    private fun expect(vararg values: String) =
        if (t.text in values) take() else fail(values.joinToString(" или "))
    private fun eat(s: String) = if (t.text == s) { take(); true } else false
    private fun lines() { while (eat("\n")) continue }
    private fun boundary() {
        if (t.text !in listOf("\n", "}", "конец блока")) fail("конец строки или }")
        lines()
    }
    private fun id() = if (identifier.matches(t.text)) take() else fail("имя")
    private fun int() = if (integer.matches(t.text)) take() else fail("целое число")
    private fun str() = if (stringToken.matches(t.text)) take() else fail("строка JSON")
    private fun literal() = when {
        number.matches(t.text) || t.text in listOf("true", "false") -> take()
        else -> str()
    }
    private fun open() { expect("{"); lines() }
    private fun close() { lines(); expect("}") }
    private fun <T> block(item: () -> T): List<T> {
        open()
        val result = mutableListOf<T>()
        do {
            result += item()
            boundary()
        } while (!eat("}"))
        return result
    }
    fun file() = buildList<Node> {
        lines()
        while (i < tokens.lastIndex) {
            add(when (t.text) {
                "type" -> {
                    take()
                    val name = id()
                    expect("=")
                    val type = type()
                    val limit = if (t.text == "{") {
                        open(); expect("length"); expect("<="); int().also { close() }
                    } else null
                    Alias(name, type, limit)
                }
                "entity" -> { take(); Group(id(), GroupKind.ENTITY, block { field(false) }) }
                "input" -> input()
                "resource" -> {
                    take()
                    val name = id()
                    expect(":")
                    val kind = expect("postgres", "rest")
                    Resource(name, kind, block {
                        if (kind.text == "postgres") {
                            expect("table")
                            Group(id(), GroupKind.TABLE, block { column() })
                        } else endpoint()
                    })
                }
                "contract" -> contract()
                "let" -> step()
                "response", "update", "remove", "for", "when", "http" ->
                    throw Misplaced(t, "Операция ${t.text} допустима только внутри контракта")
                else -> fail("type, entity, input, resource, contract или let")
            })
            boundary()
        }
    }
    private fun type(): TypeRef {
        var depth = 0
        while (t.text == "list" && tokens[i + 1].text == "[") {
            take(); take(); depth++
        }
        val base = id()
        repeat(depth) { expect("]") }
        return TypeRef(base, depth)
    }
    private fun field(param: Boolean): Field {
        val title = if (eat("@title")) str().also { lines() } else null
        val name = id()
        expect(":")
        val type = type()
        val principal = param && eat("from")
        if (principal) expect("principal")
        return Field(name, type, title, principal)
    }
    private fun column(): Field {
        val name = id()
        val pk = eat("primary")
        if (pk) expect("key")
        val storage = expect("varchar", "jsonb")
        val width = if (storage.text == "varchar") {
            expect("("); int().also { expect(")") }
        } else null
        expect(":")
        return Field(name, type(), pk = pk, storage = storage, width = width)
    }
    private fun input() = Group(expect("input"), GroupKind.INPUT, block { field(true) })
    private fun endpoint(): Endpoint {
        val verb = expect("GET", "POST")
        val path = str()
        expect("as")
        val name = id()
        open()
        val input = input()
        lines()
        val response = expect("response")
        expect("200")
        val output = Group(response, GroupKind.OUTPUT, block { field(false) })
        close()
        return Endpoint(name, verb, path, input, output)
    }
    private fun contract(): Contract {
        expect("contract")
        val name = id()
        open()
        expect("http")
        val verb = expect("GET", "POST")
        val path = str()
        boundary()
        val input = input()
        lines()
        val steps = mutableListOf<Step>()
        while (t.text != "response") {
            steps += step()
            boundary()
        }
        steps += response()
        close()
        return Contract(name, verb, path, input, steps)
    }
    private fun response(): Response {
        val name = expect("response")
        val status = int()
        val body = if (t.text == "{") {
            open(); expect("body"); expect("="); ref().also { close() }
        } else null
        return Response(name, status, body)
    }
    private fun step(): Step {
        if (t.text == "response") throw Misplaced(t, "Ответ допустим в конце контракта или в when invalid input")
        val keyword = expect("let", "when", "for", "remove", "update")
        return when (keyword.text) {
            "let" -> { val name = id(); expect("="); Let(name, expr()) }
            "when" -> if (eat("invalid")) {
                expect("input"); open()
                Branch(keyword, null, listOf(response())).also { close() }
            } else {
                val condition = ref()
                expect("is"); expect("not"); expect("empty")
                Branch(keyword, condition, block { step() })
            }
            "for" -> {
                expect("each")
                val name = id()
                expect("in")
                Loop(name, ref(), block { step() })
            }
            "remove" -> {
                val ids = ref()
                expect("from")
                Remove(keyword, ids, ref())
            }
            else -> {
                val table = id()
                expect("set")
                val column = id()
                expect("=")
                val value = ref()
                Update(keyword, access(table, column), value)
            }
        }
    }
    private fun access(table: Token, column: Token): Access {
        expect("where")
        val key = id()
        expect("=")
        return Access(table, column, key, ref())
    }
    private fun path() = buildList { while (eat(".")) add(id()) }
    private fun ref(): Ref { expect(":"); return Ref(id(), path()) }
    private fun expr(): Expr {
        if (t.text == ":") {
            val source = ref()
            if (eat("where")) {
                val field = id()
                val op = expect("=", "!=", "in")
                if (op.text == "in") {
                    expect("[")
                    val values = mutableListOf(literal())
                    while (eat(",")) values += literal()
                    expect("]")
                    return Filter(source, field, op, values, null)
                }
                return if (t.text == ":") Filter(source, field, op, emptyList(), ref())
                    else Filter(source, field, op, listOf(literal()), null)
            }
            return if (t.text in listOf("except", "+", "-")) Value(source, take(), ref()) else Value(source)
        }
        val name = id()
        if (t.text != "(") {
            if (name.text == "sum") return Value(ref(), name)
            if (name.text == "select") {
                val column = id()
                expect("from")
                return Select(access(id(), column))
            }
        }
        expect("(")
        val args = mutableListOf<Ref>()
        if (!eat(")")) {
            args += ref()
            while (eat(",")) args += ref()
            expect(")")
        }
        return Call(name, args, path())
    }
}
