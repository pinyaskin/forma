package forma

private fun String.escape() = buildString {
    for (c in this@escape) append(when (c) {
        '&' -> "&amp;"
        '<' -> "&lt;"
        '>' -> "&gt;"
        '\n' -> "<br>"
        '\r' -> "&#13;"
        '\\', '`', '|', '*', '_', '[', ']', '~', '!' -> "\\$c"
        else -> c
    })
}
private fun code(value: String) = if (value.any { it in "`|\r\n" })
    "<code>${value.escape()}</code>" else "`$value`"
private fun Token.id() = code(text)
private fun Ref.show() = code(source())
private fun TypeRef.show() = code(Type(base.text, depth).toString())

fun Document.render(): String {
    require(valid) { "Ошибки анализа" }
    val templates = Russian(this)
    return buildString {
        var offset = 0
        for (b in blocks) {
            append(source, offset, b.start)
            append(b.nodes.joinToString("\n\n") { templates.node(it) })
            offset = b.end
        }
        append(source, offset, source.length)
    }
}

private class Russian(val doc: Document) {
    private fun table(rows: List<String>) = """
        |Поле | Тип | Обязательно | Источник | Ограничения | Подпись
        |--- | --- | --- | --- | --- | ---
    """.trimMargin() + "\n" + rows.joinToString("\n")

    private fun fields(group: Group) = table(group.fields.map { f ->
        val source = when {
            f.principal -> "principal"
            f.storage != null -> code(f.storage.text + (f.width?.let { "(${it.text})" } ?: ""))
            group.kind == GroupKind.INPUT -> "вход"
            group.kind == GroupKind.OUTPUT -> "ответ"
            else -> "—"
        }
        val constraints = buildList {
            if (f.pk) add("первичный ключ")
            doc.limits[f.type.base.text]?.let { add("длина ≤ $it") }
        }.joinToString(", ").ifEmpty { "—" }
        "${f.name.id()} | ${f.type.show()} | да | $source | $constraints | ${f.title?.decoded()?.escape() ?: "—"}"
    })

    private fun http(verb: Token, path: Token) = code(verb.text + " " + path.decoded())

    fun node(n: Node): String = when (n) {
        is Alias -> "**Тип ${n.name.id()}**\n\n" + table(listOf(
            "${n.name.id()} | ${n.type.show()} | да | — | ${n.limit?.let { "длина ≤ ${it.text}" } ?: "—"} | —"))
        is Group -> {
            val label = when (n.kind) {
                GroupKind.ENTITY -> "Сущность ${n.name.id()}"
                GroupKind.TABLE -> "Таблица ${n.name.id()}"
                GroupKind.INPUT -> "Входные данные"
                GroupKind.OUTPUT -> "Ответ HTTP 200"
            }
            "**$label**\n\n" + fields(n)
        }
        is Resource -> "**Ресурс ${n.name.id()} (${n.kind.text})**\n\n" +
            n.members.joinToString("\n\n") { node(it) }
        is Endpoint -> "**${n.name.id()} · ${http(n.verb, n.path)}**\n\n${node(n.input)}\n\n${node(n.output)}"
        is Contract -> "**${n.name.id()} · ${http(n.verb, n.path)}**\n\n${node(n.input)}\n\n" + steps(n.steps)
        is Step -> step(n)
        is Field -> error("Поле вне таблицы")
    }

    private fun Access.where() = code(key.text + " = " + by.source())
    private fun let(n: Let): String {
        val result = n.name.id()
        return when (val e = n.expr) {
            is Call -> {
                val method = doc.methods.getValue(e.method.text)
                val args = method.input.fields.zip(e.args).joinToString(", ") { (f, a) ->
                    code(f.name.text + " = " + a.source())
                }
                val output = if (e.path.isEmpty()) "ответ" else "поле ${code(e.path.joinToString(".") { it.text })} ответа"
                "Вызвать ${http(method.verb, method.path)} с $args. Сохранить $output в $result."
            }
            is Select -> with(e.access) {
                "Получить ${column.id()} из ${table.id()} по ${where()} и сохранить в $result."
            }
            is Filter -> {
                val values = e.other?.source() ?: e.literals.joinToString(", ") { it.text }
                val op = when (e.op.text) {
                    "in" -> "∈ {$values}"
                    "!=" -> "≠ $values"
                    "=" -> "= $values"
                    else -> error("Нет шаблона предиката")
                }
                "В $result оставить элементы ${e.ref.show()}, для которых ${code(e.field.text + " " + op)}."
            }
            is Value -> when (e.op?.text) {
                null -> "$result = ${e.ref.show()}."
                "sum" -> "$result = сумма ${e.ref.show()}."
                "except" -> "В $result сохранить ${e.ref.show()} без всех вхождений элементов ${e.right!!.show()}, сохранив порядок."
                "+", "-" -> "$result = ${e.ref.show()} ${e.op.text} ${e.right!!.show()}."
                else -> error("Нет шаблона выражения")
            }
        }
    }

    private fun steps(items: List<Step>, nested: Boolean = false) =
        items.mapIndexed { i, s ->
            val prefix = if (nested) "- " else "${i + 1}. "
            prefix + step(s).replace("\n", "\n" + " ".repeat(prefix.length))
        }.joinToString("\n")

    private fun step(s: Step): String = when (s) {
        is Let -> let(s)
        is Branch -> (s.condition?.let { "Если список ${it.show()} не пуст" }
            ?: "Если структура входных данных неверна") + ", выполнить\n" + steps(s.steps, true)
        is Loop -> "Для каждого ${s.name.id()} из ${s.source.show()} по порядку выполнить\n" + steps(s.steps, true)
        is Remove -> "Локально удалить из ${s.target.show()} все вхождения элементов ${s.ids.show()}, сохранив порядок остальных."
        is Update -> with(s.access) {
            "Обновить ${code(table.text + "." + column.text)} значением ${s.value.show()} по ${where()}."
        }
        is Response -> "Вернуть HTTP ${s.status.text}" + (s.body?.let { " с телом ${it.show()}" } ?: "") +
            " и завершить обработку."
    }
}
