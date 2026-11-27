# Structural Edits in `edit_file`

`edit_file` applies a multi-line edit that adds or removes a definition line, like any other edit.
Its write policy is stricter: when the edit leaves a **parse error** that the file did not have,
nothing is written and the answer says so. `edit_code` has the same policy.

## What makes an edit structural

All of these must be true:

1. The edit spans **multiple lines** (single-line edits are never structural)
2. The target file is a **source file** (not Markdown, TOML, JSON, etc.)
3. The language has **LSP support** in codescout (Rust, Python, Go, TypeScript/JS, Java, Kotlin, C/C++, C#, Ruby)
4. The `old_string` or the `new_string` has a **language-specific definition keyword** on a line that the edit adds, removes or changes. A keyword on an unchanged context line does not count.

The keywords are per language: `fn` counts for Rust, `def` for Python, `func` for Go, and so on.
A comment or a string literal that holds a keyword of another language does not count.

### Language keyword table

| Language | Keywords |
|---|---|
| Rust | `fn`, `async fn`, `struct`, `impl`, `trait`, `enum` |
| Python | `def`, `async def`, `class` |
| Go | `func`, `struct`, `interface` |
| TypeScript / JS | `function`, `async function`, `class`, `interface`, `enum` |
| Java | `class`, `interface`, `enum` |
| Kotlin | `fun`, `class`, `interface`, `enum` |
| C / C++ | `struct`, `class`, `enum` |
| C# | `class`, `struct`, `interface`, `enum` |
| Ruby | `def`, `class` |

Non-LSP languages (Lua, Bash, PHP, etc.) and all single-line edits keep the ordinary policy.

## What happens

- **The edit parses.** It is applied.
- **The edit introduces a parse error** that the file did not have. Nothing is written, in a single
  edit or in an `edits[]` batch (the batch is rejected as a whole; the message names the structural
  edit, or, when the batch holds several, says how many and which is first). The answer is a
  `RecoverableError`:

  ```
  edit_file left the file syntactically invalid after a structural edit ("fn ") — nothing was written
  ```

  The hint names the `edit_code` call that fits the edit:

  | Edit shape | Suggested call |
  |---|---|
  | `new_string` is empty | `edit_code(action="remove")` |
  | `new_string` is longer than `old_string` | `edit_code(action="insert")` |
  | Replacing a function or struct body | `edit_code(action="replace")` |

- **The file already had a parse error** before the edit. The edit is applied: an error the edit
  did not make never rejects it.
- **Any other edit** is written first. A parse error that it introduces comes back as a `warning`
  in the answer.

Python indentation errors that tree-sitter does not flag (a dedent to a column no block has)
only produce the warning, for structural edits too.

## What the check cannot see

The check reads parse errors. It cannot tell whether the text landed in the right symbol. For a
new symbol, or a body beside similar ones, `edit_code` places it by name, through the language
server.
