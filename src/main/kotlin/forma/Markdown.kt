package forma

import org.commonmark.node.FencedCodeBlock
import org.commonmark.parser.IncludeSourceSpans
import org.commonmark.parser.Parser

private val markdown = Parser.builder().includeSourceSpans(IncludeSourceSpans.BLOCKS).build()

fun compile(file: String, source: String): Document {
    val doc = Document(file, source)
    val lines = source.lines()
    val offsets = listOf(0) + Regex("\\r\\n?|\\n").findAll(source).map { it.range.last + 1 }.toList()
    fun parse(first: Int, end: Int, startOffset: Int, endOffset: Int) {
        try {
            val tokens = lex(file, lines, first, end)
            doc.blocks += Block(startOffset, endOffset, FormaParser(tokens).file())
        } catch (e: Syntax) {
            doc.report("E001", e.at, e.message!!)
        } catch (e: Misplaced) {
            doc.report("E202", e.at, e.message!!)
        }
    }
    if (file.endsWith(".form")) parse(0, lines.size, 0, source.length)
    else {
        var node = markdown.parse(source).firstChild
        while (node != null) {
            if (node is FencedCodeBlock && node.info.trim() == "forma") {
                val first = node.sourceSpans.first().lineIndex
                val last = node.sourceSpans.last().lineIndex
                val fence = lines[first].trimStart().takeWhile { it == '`' || it == '~' }
                val close = lines[last].trim()
                if (last == first || !close.startsWith(fence) || close.any { it != fence.first() }) {
                    doc.report("E001", Token(fence, Pos(file, first + 1, lines[first].indexOf(fence) + 1)),
                        "Ожидалось закрытие $fence, получен конец файла")
                } else parse(first + 1, last, offsets[first], offsets[last] + lines[last].length)
            }
            node = node.next
        }
    }
    if (doc.valid) Analyzer(doc).run()
    doc.diagnostics.sortWith(compareBy({ it.file }, { it.line }, { it.column }, { it.code }))
    return doc
}
