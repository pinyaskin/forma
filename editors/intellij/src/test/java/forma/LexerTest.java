package forma;

import com.intellij.psi.TokenType;
import com.intellij.psi.tree.IElementType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

import static forma.FormaLexer.*;

public final class LexerTest {
    public static void main(String[] args) throws Exception {
        expect("entity Order { id:long }", WORD, TYPE, CURLY, NAME, OP, TYPE, CURLY);
        expect("@json \"a\\\"//б\" // end\r\nlet x = -1.25", ANNOTATION, TEXT, COMMENT, WORD, NAME, OP, NUMERIC);
        expect(":order.key != null", OP, REF, PERIOD, NAME, OP, VALUE);
        expect("let ok = contains(:rows, true)", WORD, NAME, OP, CALL, ROUND, OP, REF, SEPARATOR, VALUE, ROUND);
        expect("\"unfinished\nhttp POST \"/v1\"", TEXT, WORD, WORD, TEXT);
        expect("length <= 12", WORD, OP, NUMERIC);
        expect("\"\\" + "n\\t".repeat(20000) + "\"", TEXT);
        var highlighter = new FormaHighlighterFactory().getSyntaxHighlighter(null, null);
        if (highlighter.getTokenHighlights(WORD).length != 1) throw new AssertionError("Keyword color");

        var fence = Pattern.compile("(?ms)^```forma\\R(.*?)^```");
        int samples = 0;
        try (var paths = Files.walk(Path.of(args[0]))) {
            for (Path path : paths.filter(Files::isRegularFile).toList()) {
                if (path.toString().endsWith(".form")) {
                    check(path, Files.readString(path));
                    samples++;
                } else if (path.toString().endsWith(".md")) {
                    var blocks = fence.matcher(Files.readString(path));
                    while (blocks.find()) {
                        check(path, blocks.group(1));
                        samples++;
                    }
                }
            }
        }
        if (samples == 0) throw new AssertionError("Missing examples");
        System.out.println("Checked " + samples + " Forma files and Markdown blocks");
    }

    private static void expect(String source, IElementType... expected) {
        var actual = new ArrayList<IElementType>();
        var lexer = new FormaLexer();
        for (lexer.start(source); lexer.getTokenType() != null; lexer.advance()) {
            if (lexer.getTokenType() != TokenType.WHITE_SPACE) actual.add(lexer.getTokenType());
        }
        if (!actual.equals(List.of(expected))) throw new AssertionError(actual);
    }

    private static void check(Path path, String source) {
        var lexer = new FormaLexer();
        var restart = new FormaLexer();
        int offset = 0;
        for (lexer.start(source); lexer.getTokenType() != null; lexer.advance()) {
            restart.start(source, offset, source.length(), lexer.getState());
            if (lexer.getTokenStart() != offset || lexer.getTokenEnd() <= offset
                    || restart.getTokenType() != lexer.getTokenType() || restart.getTokenEnd() != lexer.getTokenEnd()
                    || lexer.getTokenType() == TokenType.BAD_CHARACTER) {
                throw new AssertionError(path + " at " + offset + ": " + lexer.getTokenText());
            }
            offset = lexer.getTokenEnd();
        }
        if (offset != source.length()) throw new AssertionError(path);
    }
}