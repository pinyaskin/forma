package forma

import com.google.gson.GsonBuilder
import com.google.gson.JsonPrimitive
import com.google.gson.JsonSerializer

// Serialize only syntax, excluding locations. Only membership lists are sets.
private val syntax = GsonBuilder().registerTypeAdapter(Token::class.java,
    JsonSerializer<Token> { t, _, _ -> JsonPrimitive(if (t.text.startsWith('"')) t.decoded() else t.text) }
).create()

private fun Step.normalized(): Step = when (this) {
    is Branch -> copy(steps = steps.map { it.normalized() })
    is Loop -> copy(steps = steps.map { it.normalized() })
    is Let -> if (expr is Filter && expr.op.text == "in")
        copy(expr = expr.copy(literals = expr.literals.map { it.copy(text = it.canonical()) }
            .distinctBy { it.text }.sortedBy { it.text }))
        else this
    else -> this
}

private fun Node.shape() = syntax.toJson(when (this) {
    is Contract -> copy(steps = steps.map { it.normalized() })
    is Let -> normalized()
    else -> this
})

private fun Document.prose() = buildString {
    var offset = 0
    for (block in blocks) {
        append(source, offset, block.start)
        offset = block.end
    }
    append(source, offset, source.length)
}

private fun Node.key() = (if (this is Group) kind.name else javaClass.simpleName).lowercase() + " " + name.text
private fun Node.membership(): Set<String>? =
    ((this as? Let)?.expr as? Filter)?.takeIf { it.op.text == "in" }?.literals?.map { it.canonical() }?.toSet()

private fun membershipDelta(left: Node, right: Node): String {
    val before = left.membership() ?: return ""
    val after = right.membership() ?: return ""
    return ((before - after).sorted().map { "-$it" } + (after - before).sorted().map { "+$it" })
        .joinToString("") { " $it" }
}

private fun localDeltas(left: List<Step>, right: List<Step>): List<String> = buildList {
    val oldLets = left.filterIsInstance<Let>().associateBy { it.name.text }
    for (step in right.filterIsInstance<Let>()) {
        val old = oldLets[step.name.text] ?: continue
        val delta = membershipDelta(old, step)
        if (delta.isNotEmpty()) add("  let ${step.name.text}$delta")
    }
    for ((a, b) in left.zip(right)) {
        if (a is Branch && b is Branch && syntax.toJson(a.condition) == syntax.toJson(b.condition))
            addAll(localDeltas(a.steps, b.steps))
        if (a is Loop && b is Loop && a.name.text == b.name.text)
            addAll(localDeltas(a.steps, b.steps))
    }
}

fun diff(old: Document, new: Document): List<String> = buildList {
    require(old.valid && new.valid)
    val a = old.nodes.associateBy { it.key() }
    val b = new.nodes.associateBy { it.key() }
    val changed = linkedSetOf<String>()
    for (key in a.keys + b.keys) {
        val left = a[key]
        val right = b[key]
        when {
            left == null -> add("Добавлено $key")
            right == null -> add("Удалено $key")
            left.shape() != right.shape() -> {
                add("Изменено $key${membershipDelta(left, right)}")
                if (left is Contract && right is Contract) addAll(localDeltas(left.steps, right.steps))
            }
            else -> continue
        }
        changed.add(key)
    }
    val common = a.keys.intersect(b.keys)
    if (a.keys.filter { it in common && a[it] is Let } != b.keys.filter { it in common && b[it] is Let })
        add("Изменён порядок расчётов")
    val affected = linkedSetOf<String>()
    for (doc in listOf(old, new)) {
        val roots = doc.nodes.filter { it.key() in changed }.flatMap {
            when (it) {
                is Resource -> it.members.map(Node::name) + it.name
                is Group -> it.fields.map(Field::name) + it.name
                else -> listOf(it.name)
            }
        }.toSet()
        val consumers = doc.index.affected(roots)
        doc.nodes.filter { it.name in consumers && it.key() !in changed }.forEach { affected.add(it.name.text) }
    }
    if (affected.isNotEmpty()) add("Зависимые правила ${affected.joinToString(", ")}")
    if (old.prose() != new.prose()) add("Изменён текст Markdown")
}
