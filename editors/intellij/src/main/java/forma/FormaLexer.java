package forma;

import com.intellij.lexer.LexerBase;
import com.intellij.openapi.editor.colors.TextAttributesKey;
import com.intellij.psi.TokenType;
import com.intellij.psi.tree.IElementType;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.jetbrains.annotations.NotNull;

import static com.intellij.openapi.editor.DefaultLanguageHighlighterColors.*;

final class FormaLexer extends LexerBase {
    static final class Token extends IElementType {
        final TextAttributesKey color;

        Token(String name, TextAttributesKey fallback) {
            super(name, FormaFileType.LANGUAGE);
            color = TextAttributesKey.createTextAttributesKey("FORMA_" + name, fallback);
        }
    }

    static final Token COMMENT = new Token("COMMENT", LINE_COMMENT);
    static final Token TEXT = new Token("STRING", STRING);
    static final Token NUMERIC = new Token("NUMBER", NUMBER);
    static final Token WORD = new Token("KEYWORD", KEYWORD);
    static final Token TYPE = new Token("TYPE", CLASS_NAME);
    static final Token VALUE = new Token("LITERAL", CONSTANT);
    static final Token ANNOTATION = new Token("ANNOTATION", METADATA);
    static final Token CALL = new Token("CALL", FUNCTION_CALL);
    static final Token REF = new Token("REFERENCE", LOCAL_VARIABLE);
    static final Token NAME = new Token("NAME", IDENTIFIER);
    static final Token OP = new Token("OPERATOR", OPERATION_SIGN);
    static final Token CURLY = new Token("BRACES", BRACES);
    static final Token SQUARE = new Token("BRACKETS", BRACKETS);
    static final Token ROUND = new Token("PARENTHESES", PARENTHESES);
    static final Token PERIOD = new Token("DOT", DOT);
    static final Token SEPARATOR = new Token("COMMA", COMMA);

    private static final Set<String> KEYWORDS = Set.of("""
        import type enum entity module service operation implements implement scenario
        contract resource input output owner primary key table default length as
        let where in except sum select from for each when invalid if is not empty or
        add update remove set to call match return
        postgres rest kafka http grpc GET POST request response headers header
        principal cookie query path body correlate with delivery at_least_once
        at_most_once exactly_once idempotent by
        """.strip().split("\\s+"));
    private static final Set<String> TYPES = Set.of(
        "string", "long", "decimal", "bool", "date", "datetime", "list", "varchar", "jsonb");

    // Keep the alternatives in sync with TOKEN in src/parser.rs. Allow an unfinished
    // string while typing, but never consume the next line.
    private static final Pattern TOKEN = Pattern.compile(
        "\\p{javaWhitespace}++|//[^\\r\\n]*+|\"(?:[^\"\\\\\\r\\n]++|\\\\[^\\r\\n])*+\"?"
        + "|!=|<=|@title|@json|[A-Za-z_][A-Za-z_0-9]*+|-?[0-9]++(?:\\.[0-9]++)?|(?s:.)");

    private CharSequence buffer;
    private Matcher matcher;
    private int start, end, limit;
    private IElementType type;

    @Override
    public void start(@NotNull CharSequence text, int offset, int endOffset, int initialState) {
        buffer = text;
        matcher = TOKEN.matcher(text);
        limit = endOffset;
        end = offset;
        advance();
    }

    @Override
    public void advance() {
        start = end;
        if (start == limit) {
            type = null;
            return;
        }
        matcher.region(start, limit);
        if (!matcher.lookingAt()) throw new IllegalStateException("Unmatched character at " + start);
        end = matcher.end();
        type = classify(buffer.charAt(start));
    }

    private IElementType classify(char first) {
        if (Character.isWhitespace(first)) return TokenType.WHITE_SPACE;
        if (first == '"') return TEXT;
        if (first == '/' && end - start >= 2) return COMMENT;
        if (first == '@' && end - start > 1) return ANNOTATION;
        if (first >= '0' && first <= '9' || first == '-' && end - start > 1) return NUMERIC;
        if (first >= 'A' && first <= 'Z' || first >= 'a' && first <= 'z' || first == '_') {
            String word = matcher.group();
            int next = end;
            while (next < limit && (buffer.charAt(next) == ' ' || buffer.charAt(next) == '\t')) next++;
            if (next < limit && buffer.charAt(next) == '(') return CALL;
            if (start > 0 && buffer.charAt(start - 1) == '.') return NAME;
            if (word.equals("true") || word.equals("false") || word.equals("null")) return VALUE;
            if (TYPES.contains(word)) return TYPE;
            if (start > 0 && buffer.charAt(start - 1) == ':' && Character.isLowerCase(first)) return REF;
            if (KEYWORDS.contains(word)) return WORD;
            return Character.isUpperCase(first) ? TYPE : NAME;
        }
        return switch (first) {
            case '{', '}' -> CURLY;
            case '[', ']' -> SQUARE;
            case '(', ')' -> ROUND;
            case '.' -> PERIOD;
            case ',' -> SEPARATOR;
            case '@', ':', '?', '=', '!', '<', '>', '+', '-' -> OP;
            default -> TokenType.BAD_CHARACTER;
        };
    }

    @Override public int getState() { return 0; }
    @Override public IElementType getTokenType() { return type; }
    @Override public int getTokenStart() { return start; }
    @Override public int getTokenEnd() { return end; }
    @Override public @NotNull CharSequence getBufferSequence() { return buffer; }
    @Override public int getBufferEnd() { return limit; }
}
