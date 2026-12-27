package forma;

import com.intellij.lang.Language;
import com.intellij.openapi.fileTypes.LanguageFileType;
import javax.swing.Icon;
import org.jetbrains.annotations.NotNull;

public final class FormaFileType extends LanguageFileType {
    static final Language LANGUAGE = new Language("Forma") {};
    public static final FormaFileType INSTANCE = new FormaFileType();

    private FormaFileType() { super(LANGUAGE); }

    @Override public @NotNull String getName() { return "Forma"; }
    @Override public @NotNull String getDescription() { return "Forma requirements"; }
    @Override public @NotNull String getDefaultExtension() { return "form"; }
    @Override public Icon getIcon() { return null; }
}
