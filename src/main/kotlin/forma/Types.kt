package forma

import com.google.gson.JsonParser

internal fun Token.decoded(): String = JsonParser.parseString(text).asString
internal fun Token.canonical(): String = when {
    text.startsWith('"') -> com.google.gson.Gson().toJson(decoded())
    text.first().isDigit() || text.startsWith("-") -> text.toBigDecimal().stripTrailingZeros().toPlainString()
    else -> text
}

data class Type(val base: String, val depth: Int = 0) {
    override fun toString() = "list[".repeat(depth) + base + "]".repeat(depth)
    fun item() = if (depth > 0) copy(depth = depth - 1) else ERROR
    fun list(n: Int = 1) = if (this == ERROR) this else copy(depth = depth + n)
    companion object { val ERROR = Type("?") }
}

internal class Schema(private val doc: Document) {
    private val primitives = setOf("string", "long", "decimal", "bool")
    private val declarations = mutableMapOf<String, Node>()
    private val resolving = mutableSetOf<String>()
    private val bases = mutableMapOf<String, String>()
    val limits = doc.limits
    val entities = mutableMapOf<String, Group>()
    val tables = mutableMapOf<String, Group>()

    fun prepare() {
        val names = mutableMapOf<String, Token>()
        fun register(n: Node) {
            doc.unique(n.name, names.putIfAbsent(n.name.text, n.name))
            doc.index.symbols[n.name] = n.name.text
        }
        for (n in doc.nodes) {
            if (n is Let) continue
            if (n is Alias || n is Group && n.kind == GroupKind.ENTITY) {
                doc.unique(n.name, declarations[n.name.text]?.name)
                doc.index.symbols[n.name] = n.name.text
            } else register(n)
            when (n) {
                is Alias, is Group -> if (n !is Group || n.kind == GroupKind.ENTITY) {
                    if (n.name.text in primitives) doc.report("E102", n.name, "Встроенный тип ${n.name.text}")
                    declarations[n.name.text] = n
                    if (n is Group) entities[n.name.text] = n
                }
                is Resource -> for (member in n.members) {
                    register(member)
                    doc.index.connect(member.name, n.name)
                    if (member is Group) tables[member.name.text] = member
                    if (member is Endpoint) {
                        doc.methods[member.name.text] = member
                        entities["@"+member.name.text] = member.output
                    }
                }
                else -> Unit
            }
        }
        declarations.values.forEach { resolve(it) }
        for (n in doc.nodes) when (n) {
            is Resource -> for (m in n.members) when (m) {
                is Group -> {
                    fields(m, m.name)
                    val keys = m.fields.filter { it.pk }
                    if (keys.size != 1) doc.report("E202", keys.getOrNull(1)?.name ?: m.name,
                        "Нужен один первичный ключ", keys.firstOrNull()?.name)
                }
                is Endpoint -> {
                    fields(m.input, m.name, "input.")
                    fields(m.output, m.name, "response.")
                }
                else -> Unit
            }
            is Contract -> fields(n.input, n.name)
            is Group -> if (n.kind == GroupKind.INPUT) fields(n, n.name)
            else -> Unit
        }
    }

    private fun resolve(n: Node): Type {
        doc.types[n.name]?.let { return it }
        val name = n.name.text
        resolving.add(name)
        val result = if (n is Alias) {
            val target = type(n.type, n.name)
            val base = bases[target.base] ?: target.base
            val max = n.limit?.text?.toIntOrNull()
            if (n.limit != null && (target.depth != 0 || base != "string" || max == null || max <= 0))
                doc.report("E202", n.limit, "length требует строку и положительный предел")
            listOfNotNull(max, limits[target.base]).minOrNull()?.let { limits[name] = it }
            bases[name] = base
            if (target.depth > 0 || target.base in entities || target == Type.ERROR) target else Type(name)
        } else {
            fields(n as Group, n.name)
            Type(name)
        }
        resolving.remove(name)
        doc.types[n.name] = result
        return result
    }

    private fun type(ref: TypeRef, owner: Token): Type {
        val at = ref.base
        if (at.text in primitives) return Type(at.text, ref.depth)
        val n = declarations[at.text]
        if (n == null) { doc.unknown(at, "тип"); return Type.ERROR }
        doc.index.bind(at, n.name, owner)
        if (at.text in resolving) {
            doc.report("E102", at, "Цикл типов через ${at.text}", n.name)
            return Type.ERROR
        }
        return resolve(n).list(ref.depth)
    }

    private fun fields(group: Group, owner: Token, prefix: String = "") {
        val seen = mutableMapOf<String, Token>()
        for (f in group.fields) {
            doc.unique(f.name, seen.putIfAbsent(f.name.text, f.name))
            doc.index.symbols[f.name] = "${owner.text}.$prefix${f.name.text}"
            doc.index.connect(f.name, owner)
            val t = type(f.type, f.name)
            doc.types[f.name] = t
            if (f.width != null) {
                val size = f.width.text.toIntOrNull() ?: 0
                if (t.depth != 0 || (bases[t.base] ?: t.base) != "string") doc.mismatch(f.name, "string", t)
                if (size < (limits[t.base] ?: 1))
                    doc.report("E202", f.width, "Недостаточная длина varchar для $t", declarations[t.base]?.name)
            }
        }
    }

    fun literal(at: Token, expected: Type) {
        val s = at.text
        val kind = when {
            s.startsWith('"') -> "string"
            s in listOf("true", "false") -> "bool"
            '.' in s -> "decimal"
            else -> "long"
        }
        val base = bases[expected.base] ?: expected.base
        if (expected.depth != 0 || base != kind && !(base == "decimal" && kind == "long"))
            doc.mismatch(at, expected, kind)
        else if (base == "long" && s.toLongOrNull() == null)
            doc.report("E202", at, "Переполнение long")
        else if (base == "string" && at.decoded().codePoints().count() > (limits[expected.base] ?: Int.MAX_VALUE))
            doc.report("E202", at, "Превышена длина $expected", declarations[expected.base]?.name)
    }
}

