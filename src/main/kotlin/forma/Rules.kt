package forma

internal data class Domain(val values: Set<String>, val at: Token)
internal typealias Facts = Map<String, Domain>

internal fun Document.restrict(f: Filter, facts: Facts): Facts {
    if (f.other != null) return facts
    val prior = facts[f.field.text]
    val values = f.literals.map { it.canonical() }.toSet()
    val allowed = when {
        f.op.text == "!=" -> (prior ?: return facts).values - values
        prior == null -> values
        else -> prior.values intersect values
    }
    if (prior != null) {
        if (allowed.isEmpty()) report("W211", f.literals.first(), "Предыдущий фильтр исключает все варианты", prior.at)
        else if (f.op.text != "!=") for (literal in f.literals) {
            if (literal.canonical() !in allowed)
                report("W210", literal, "Значение ${literal.text} исключено предыдущим фильтром", prior.at)
        }
    }
    if (prior?.values == allowed) return facts
    return facts + (f.field.text to Domain(allowed, f.field))
}

internal class Writes(private val doc: Document) {
    private data class Write(val contract: Contract, val at: Token, val read: Boolean)
    private val writers = mutableMapOf<String, MutableList<Write>>()
    private val visited = mutableSetOf<Pair<Contract, String>>()
    private val reads = mutableSetOf<Pair<Contract, String>>()

    fun access(c: Contract?, a: Access, update: Update?, guards: List<Ref>) {
        if (c == null) return
        val key = "${a.table.text}.${a.column.text}"
        if (visited.add(c to a.table.text))
            doc.report("W303", a.table, "Не описано отсутствие строки в ${a.table.text} для ${c.name.text}")
        if (update == null) {
            reads += c to key
            return
        }
        doc.index.conditions[update.name] = guards
        if (c.verb.text == "GET") {
            val condition = if (guards.isEmpty()) "без условия" else guards.joinToString(" и ") {
                "${it.source()} не пуст"
            }
            doc.report("W301", update.name, "GET записывает $key ($condition)")
        }
        val read = (c to key) in reads
        val previous = writers.getOrPut(key) { mutableListOf() }
        for (w in previous) if (w.contract != c && (read || w.read))
            doc.report("W302", update.name, "Возможна потеря изменения $key при параллельной записи ${w.contract.name.text} и ${c.name.text}", w.at)
        previous += Write(c, update.name, read)
    }
}

internal fun Ref.source() = ":" + (listOf(root) + path).joinToString(".") { it.text }
