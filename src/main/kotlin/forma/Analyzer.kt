package forma

internal class Analyzer(private val doc: Document) {
    private val schema = Schema(doc)
    private val writes = Writes(doc)
    private var facts = mutableMapOf<Token, Facts>()
    private var contract: Contract? = null
    private var scope = mutableMapOf<String, Node>()
    private var guards = emptyList<Ref>()
    private var loop: Loop? = null
    private lateinit var owner: Token

    fun run() {
        schema.prepare()
        for (n in doc.nodes) when (n) {
            is Group -> if (n.kind == GroupKind.INPUT) n.fields.forEach { declare(it) }
            is Let -> step(n)
            is Contract -> {
                contract = n
                val calculations = facts
                facts = mutableMapOf()
                nested(emptyMap()) {
                    n.input.fields.forEach { declare(it) }
                    n.steps.forEach { step(it) }
                }
                facts = calculations
                contract = null
            }
            else -> Unit
        }
    }

    private fun nested(values: Map<String, Node> = scope, action: () -> Unit) {
        val outer = scope
        val conditions = guards
        val current = loop
        scope = values.toMutableMap()
        action()
        scope = outer
        guards = conditions
        loop = current
    }

    private fun declare(n: Node) {
        val name = n.name
        val previous = scope.putIfAbsent(name.text, n)
        if (previous !is Field || n !is Field) doc.unique(name, previous?.name)
        doc.index.symbols[name] = (contract?.let { it.name.text + "." } ?: "") + name.text
    }

    private fun expect(at: Token, expected: Type, actual: Type) {
        if (expected != actual) doc.mismatch(at, expected, actual)
    }

    private fun field(group: Group, at: Token): Type {
        val f = group.fields.find { it.name.text == at.text }
        if (f == null) { doc.unknown(at, "поле ${group.name.text}"); return Type.ERROR }
        doc.index.bind(at, f.name, owner)
        return doc.types.getValue(f.name)
    }

    private fun project(start: Type, path: List<Token>): Type {
        var type = start
        for (at in path) {
            if (type == Type.ERROR) break
            val group = schema.entities[type.base]
            type = when {
                at.text == "flatten" && type.depth >= 2 -> type.item()
                group != null && (at.text != "flatten" || group.fields.any { it.name.text == "flatten" }) ->
                    field(group, at).list(type.depth)
                at.text == "flatten" -> {
                    doc.mismatch(at, "list[list[T]]", type)
                    Type.ERROR
                }
                else -> { doc.unknown(at, "поле $type"); Type.ERROR }
            }
        }
        return type
    }

    private fun ref(r: Ref): Type {
        val n = scope[r.root.text]
        if (n == null) { doc.unknown(r.root, "значение"); return Type.ERROR }
        doc.index.bind(r.root, n.name, owner)
        return project(doc.types.getValue(n.name), r.path)
    }

    private fun access(a: Access, update: Update? = null): Type {
        val key = ref(a.by)
        val value = update?.let { ref(it.value) }
        val table = schema.tables[a.table.text]
        if (table == null) { doc.unknown(a.table, "таблица"); return Type.ERROR }
        doc.index.bind(a.table, table.name, owner)
        val column = field(table, a.column)
        val pk = field(table, a.key)
        val primary = table.fields.singleOrNull { it.pk }
        if (primary?.name?.text != a.key.text)
            doc.report("E202", a.key, "Условие должно использовать первичный ключ", primary?.name)
        expect(a.by.root, pk, key)
        if (update != null && value != null) expect(update.value.root, column, value)
        writes.access(contract, a, update, guards)
        return column
    }

    private fun call(e: Call): Type {
        val method = doc.methods[e.method.text]
        val args = e.args.map { ref(it) }
        if (method == null) { doc.unknown(e.method, "метод"); return Type.ERROR }
        doc.index.bind(e.method, method.name, owner)
        val params = method.input.fields
        if (params.size != args.size)
            doc.report("E202", e.method, "Ожидалось аргументов ${params.size}, получено ${args.size}", method.name)
        for (i in 0 until minOf(params.size, args.size))
            expect(e.args[i].root, doc.types.getValue(params[i].name), args[i])
        return project(Type("@" + method.name.text), e.path)
    }

    private fun collection(at: Token, type: Type, entity: Boolean = false): Boolean {
        if (entity && (type.depth != 1 || type.base !in schema.entities)) {
            doc.mismatch(at, "list[сущность]", type)
            return false
        }
        if (type.depth == 0) {
            doc.mismatch(at, "list[T]", type)
            return false
        }
        return true
    }

    private fun expression(e: Expr): Type = when (e) {
        is Call -> call(e)
        is Select -> access(e.access)
        is Filter -> {
            val source = ref(e.ref)
            val other = e.other?.let { ref(it) }
            if (collection(e.ref.root, source, true)) {
                val expected = field(schema.entities.getValue(source.base), e.field)
                if (other != null) expect(e.other.root, expected, other)
                e.literals.forEach { schema.literal(it, expected) }
                if (expected != Type.ERROR) facts[owner] = doc.restrict(e, inherited(e.ref))
            }
            source
        }
        is Value -> {
            val left = ref(e.ref)
            val right = e.right?.let { ref(it) }
            when (e.op?.text) {
                null -> facts[owner] = inherited(e.ref)
                "except" -> collection(e.ref.root, left)
                "sum" -> if (left.depth != 1 || left.base !in listOf("long", "decimal"))
                    doc.mismatch(e.ref.root, "list[long] или list[decimal]", left)
                else -> if (left !in listOf(Type("long"), Type("decimal")))
                    doc.mismatch(e.ref.root, "long или decimal", left)
            }
            if (right != null) expect(e.right.root, left, right)
            if (e.op?.text == "sum") left.item() else left
        }
    }

    private fun inherited(r: Ref): Facts =
        if (r.path.isEmpty()) facts[scope[r.root.text]?.name].orEmpty() else emptyMap()

    private fun step(s: Step) {
        owner = s.name
        contract?.let { doc.index.connect(owner, it.name) }
        guards.forEach { doc.index.uses[it.root]?.let { target -> doc.index.connect(target, owner) } }
        when (s) {
            is Let -> {
                doc.types[owner] = expression(s.expr)
                declare(s)
            }
            is Update -> access(s.access, s)
            is Response -> {
                if (s.status.text.toIntOrNull() !in 100..599)
                    doc.report("E202", s.status, "HTTP-статус вне диапазона 100–599")
                if (s.body != null) {
                    ref(s.body)
                    if (s.status.text.toIntOrNull() == 204) doc.report("E202", s.status, "Для 204 запрещено тело")
                }
            }
            is Branch -> nested {
                if (s.condition == null) {
                    if (s != contract?.steps?.first()) doc.report("E202", owner, "Проверка входа должна быть первой")
                } else {
                    collection(s.condition.root, ref(s.condition))
                    guards = guards + s.condition
                }
                s.steps.forEach { step(it) }
            }
            is Loop -> nested {
                val type = ref(s.source)
                collection(s.source.root, type, true)
                doc.types[owner] = type.item()
                declare(s)
                loop = s
                guards = guards + s.source
                s.steps.forEach { step(it) }
            }
            is Remove -> {
                val ids = ref(s.ids)
                val target = ref(s.target)
                val current = loop
                if (current == null || current.name != scope[s.target.root.text]?.name ||
                    s.target.path.size != 1 || scope[current.source.root.text] !is Let ||
                    current.source.path.isNotEmpty())
                    doc.report("E202", owner, "remove допустим для поля текущего элемента локального списка")
                collection(s.target.root, target)
                expect(s.ids.root, target, ids)
                facts.clear()
            }
        }
    }
}
