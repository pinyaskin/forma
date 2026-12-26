package forma

data class Pos(val file: String, val line: Int, val column: Int)
data class Token(val text: String, val pos: Pos)
data class Diagnostic(val code: String, val severity: String, val message: String,
                      val file: String, val line: Int, val column: Int, val related: List<Pos>)

sealed interface Node { val name: Token }
data class TypeRef(val base: Token, val depth: Int)
data class Alias(override val name: Token, val type: TypeRef, val limit: Token?) : Node
data class Field(override val name: Token, val type: TypeRef, val title: Token? = null,
                 val principal: Boolean = false, val pk: Boolean = false, val storage: Token? = null,
                 val width: Token? = null) : Node
enum class GroupKind { ENTITY, INPUT, TABLE, OUTPUT }
data class Group(override val name: Token, val kind: GroupKind, val fields: List<Field>) : Node
data class Resource(override val name: Token, val kind: Token, val members: List<Node>) : Node
data class Endpoint(override val name: Token, val verb: Token, val path: Token,
                    val input: Group, val output: Group) : Node
data class Contract(override val name: Token, val verb: Token, val path: Token,
                    val input: Group, val steps: List<Step>) : Node

data class Ref(val root: Token, val path: List<Token>)
sealed interface Expr
data class Value(val ref: Ref, val op: Token? = null, val right: Ref? = null) : Expr
data class Filter(val ref: Ref, val field: Token, val op: Token,
                  val literals: List<Token>, val other: Ref?) : Expr
data class Call(val method: Token, val args: List<Ref>, val path: List<Token>) : Expr
data class Access(val table: Token, val column: Token, val key: Token, val by: Ref)
data class Select(val access: Access) : Expr

sealed interface Step : Node
data class Let(override val name: Token, val expr: Expr) : Step
data class Update(override val name: Token, val access: Access, val value: Ref) : Step
data class Loop(override val name: Token, val source: Ref, val steps: List<Step>) : Step
data class Remove(override val name: Token, val ids: Ref, val target: Ref) : Step
data class Branch(override val name: Token, val condition: Ref?, val steps: List<Step>) : Step
data class Response(override val name: Token, val status: Token, val body: Ref?) : Step

data class Block(val start: Int, val end: Int, val nodes: List<Node>)
class Document(val file: String, val source: String) {
    val blocks = mutableListOf<Block>()
    val nodes get() = blocks.flatMap { it.nodes }
    val diagnostics = mutableListOf<Diagnostic>()
    val valid get() = diagnostics.none { it.severity == "error" }
    val index = Index()
    val methods = mutableMapOf<String, Endpoint>()
    val limits = mutableMapOf<String, Int>()
    val types = mutableMapOf<Token, Type>()
    fun report(code: String, at: Token, message: String, related: Token? = null) {
        val p = at.pos
        diagnostics += Diagnostic(code, if (code.startsWith("E")) "error" else "warning",
            message, file, p.line, p.column, listOfNotNull(related?.pos))
    }
}

