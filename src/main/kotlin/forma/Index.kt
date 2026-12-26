package forma

class Index {
    val symbols = linkedMapOf<Token, String>()
    val uses = linkedMapOf<Token, Token>()
    val consumers = mutableMapOf<Token, MutableSet<Token>>()
    val conditions = mutableMapOf<Token, List<Ref>>()

    fun connect(target: Token, owner: Token) {
        if (target != owner) consumers.getOrPut(target) { linkedSetOf() }.add(owner)
    }

    fun bind(at: Token, target: Token, owner: Token) {
        uses[at] = target
        connect(target, owner)
    }

    fun refs(name: String): List<Pos> = uses.filterValues { symbols[it] == name }
        .keys.map { it.pos }.sortedWith(compareBy({ it.line }, { it.column }))

    fun affected(start: Set<Token>): Set<Token> {
        val seen = start.toMutableSet()
        val queue = ArrayDeque(start)
        while (queue.isNotEmpty()) {
            for (next in consumers[queue.removeFirst()].orEmpty()) if (seen.add(next)) queue.add(next)
        }
        return seen - start
    }
}

internal fun Document.unique(at: Token, previous: Token?) {
    if (previous != null) report("E102", at, "Повторное объявление или затенение ${at.text}", previous)
}

internal fun Document.unknown(at: Token, kind: String) =
    report("E101", at, "Неизвестное имя ($kind) ${at.text}")

internal fun Document.mismatch(at: Token, expected: Any, got: Any) {
    if (got != Type.ERROR && expected != Type.ERROR)
        report("E201", at, "Ожидался тип $expected, получен $got")
}
