package forma

import com.google.gson.GsonBuilder
import com.sun.jna.Library
import com.sun.jna.Native
import java.io.IOException
import java.io.PrintStream
import java.nio.charset.Charset
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption.*
import kotlin.system.exitProcess

private interface WindowsConsole : Library {
    fun GetConsoleOutputCP(): Int
}

private fun outputCharset(): Charset {
    val console = System.console() ?: return Charsets.UTF_8
    if (!System.getProperty("os.name").startsWith("Windows")) return console.charset()
    // JDK 21 can report the input code page even when PowerShell changed only output.
    return try {
        when (val cp = Native.load("kernel32", WindowsConsole::class.java).GetConsoleOutputCP()) {
            65001 -> Charsets.UTF_8
            else -> Charset.forName("cp$cp")
        }
    } catch (_: LinkageError) {
        console.charset()
    } catch (_: IllegalArgumentException) {
        console.charset()
    }
}

fun main(args: Array<String>) {
    val charset = outputCharset()
    val out = PrintStream(System.out, true, charset)
    val err = PrintStream(System.err, true, charset)
    exitProcess(cli(args.toList(), out, err))
}

private fun save(input: Path, output: Path, text: String) {
    require(!Files.exists(output) || !Files.isSameFile(input, output)) { "Нельзя перезаписать исходник" }
    val dir = output.toAbsolutePath().parent
    Files.createDirectories(dir)
    val temp = Files.createTempFile(dir, ".forma-", ".tmp")
    try {
        Files.writeString(temp, text)
        try {
            Files.move(temp, output, REPLACE_EXISTING, ATOMIC_MOVE)
        } catch (_: java.nio.file.AtomicMoveNotSupportedException) {
            Files.move(temp, output, REPLACE_EXISTING)
        }
    } finally {
        Files.deleteIfExists(temp)
    }
}

private fun Pos.show() = "$file:$line:$column"
private const val usage = "forma check файл [--json] [--strict] | render файл [-o путь] | refs файл имя | diff файл файл"

fun cli(args: List<String>, out: PrintStream = System.out, err: PrintStream = System.err): Int {
    try {
        val command = args.firstOrNull()
        val options = args.drop(2)
        require(args.size >= 2 && when (command) {
            "check" -> options.distinct().size == options.size && options.all { it in listOf("--strict", "--json") }
            "render" -> options.isEmpty() || options.size == 2 && options.first() == "-o"
            "refs" -> options.size == 1 && Regex("[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*").matches(options.first())
            "diff" -> options.size == 1
            else -> false
        }) { usage }
        fun read(file: String) = compile(file, Files.readString(Path.of(file)))
        val doc = read(args[1])
        val other = if (command == "diff") read(args[2]) else null
        val diagnostics = (doc.diagnostics + other?.diagnostics.orEmpty()).sortedBy { it.file }
        if (command == "check" && "--json" in options)
            out.println(GsonBuilder().disableHtmlEscaping().create().toJson(diagnostics))
        else diagnostics.forEach { d ->
            val related = d.related.joinToString("") { " (см. ${it.show()})" }
            err.println("${d.file}:${d.line}:${d.column} ${d.severity} ${d.code} ${d.message}$related")
        }
        if (!doc.valid || other?.valid == false ||
            command == "check" && "--strict" in options && diagnostics.isNotEmpty()) return 1
        when (command) {
            "render" -> if (options.isEmpty()) out.print(doc.render())
                else save(Path.of(args[1]), Path.of(args[3]), doc.render())
            "refs" -> doc.index.refs(args[2]).forEach { out.println(it.show()) }
            "diff" -> diff(doc, other!!).forEach(out::println)
        }
        return 0
    } catch (e: Exception) {
        if (e !is IOException && e !is IllegalArgumentException && e !is SecurityException) throw e
        err.println(e.message)
        return 2
    }
}

