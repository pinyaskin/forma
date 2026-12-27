# Forma for IntelliJ Platform

The plugin highlights `.form` files and registers the language for `forma` code fences with the JetBrains Markdown plugin. It uses the editor's color scheme. It runs locally without a language server or the Forma CLI. Use `forma check` for diagnostics.

## Install

In a JetBrains IDE based on IntelliJ Platform 2025.2 or later, open **Settings → Plugins → ⚙ → Install Plugin from Disk** and select the ZIP from `build/distributions/`. Restart if prompted.

Open [modules.form](../../examples/logical/modules.form) and [journeys.form.md](../../examples/logical/journeys.form.md) to check the colors. For Markdown, enable the Markdown plugin and language injection in code fences.

IntelliJ IDEA's GUI Designer also uses `*.form`. If a Forma file opens as a UI form, right-click it in the Project view and choose **Override File Type → Forma**. If you also work with Swing forms, keep their existing association and override individual Forma files.

## Build and test

Use JDK 21 and set `IDE_HOME` to the installed IDE directory containing `lib/app.jar` (on macOS, the app's `Contents` directory). From this directory, run `./gradlew buildPlugin`. On Windows, for example, run

```powershell
$env:IDE_HOME = "$env:LOCALAPPDATA\Programs\GoLand"
.\gradlew.bat buildPlugin
```

The build uses the local IDE libraries only for compilation and tests. Run `./gradlew lexerTest` to check token categories, handling of unfinished strings and incremental lexer restarts across repository examples. When changing syntax, update the lexer alongside [the compiler parser](../../src/parser.rs).
