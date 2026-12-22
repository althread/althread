# Online editor

## Running programs

| Action | Shortcut | What it does |
| --- | --- | --- |
| **Run** | `Ctrl/Cmd+Enter` | Executes the open `.alt` file once, in a random order. |
| **Check** | `Ctrl/Cmd+Shift+Enter` | Explores every reachable state, to find deadlocks and violated properties. |
| **Step** | | You choose which process executes next (`1`–`9`), and undo with `Backspace`. |

The three actions produce the same kind of result, displayed next to the editor
or below it:

- A banner with the verdict, and the file that was executed. It says when a file
  changed since. **Stop** cancels an action.
- After a check, one line for each property: the absence of deadlock, the
  `always` conditions and the `check` blocks. After a deadlock, the blocked
  processes and what they wait for.
- A timeline of the execution or of the counterexample. `←` / `→` move along it
  (ignored while typing). The Console, Execution, Messages and States tabs, and
  the lines highlighted in the editor, all follow its current step.

The menu next to **Check** sets the state limit, and whether deadlocks are
reported. When a graph has too many states, only the counterexample and its
neighbours (or the first states) are displayed. The states with a dashed border
have hidden successors: double-click them to show more.

### How it works

Programs are executed by the WASM package (`src/`) in a worker
(`app/workers/`), so the page never freezes and an action can always be stopped.
The worker keeps the graph of the last check and the session of the step mode,
and sends states only when they are displayed. `app/hooks/useExecution.ts` holds
the state of the results: every view reads the same trace and the same cursor.

Files, tabs and preferences are kept in the `localStorage` of the browser.

## Althread language server

`.alt` buffers use an LSP 3.17 client over JSON-RPC messages to a dedicated
browser worker. No backend service or network connection is needed for language
features. This worker is separate from execution and model checking.

Available features:

- Contextual completion (`Ctrl+Space`), local and shared bindings, parameters,
  functions, concurrent programs, imported namespaces and snippets.
- Type-aware list and tuple members, including chained calls.
- Types and signatures on hover; argument hints while typing a call.
- Definition navigation (`F12` or Ctrl/Cmd+click), including imported files.
- References (`Shift+F12`) and symbol rename (`F2`) across project files.
- Debounced diagnostics from the existing Althread WASM compiler.

The client overlays the active unsaved buffer on the virtual project files. It
synchronizes full document changes with monotonically increasing versions, closes
removed documents, rejects stale results and terminates workers when their editor
session ends. Navigation uses full file paths, including nested directories and
installed packages. Rename refuses name capture, collisions and edits to `deps/`.

The recovery-oriented semantic index in `app/lsp/analysis.ts` stays available when
code is incomplete. It currently infers types from annotations, literals, names,
function returns and supported member calls; expressions it cannot infer display
`unknown`. It is not a replacement for the compiler's type checker. Formatting,
code actions and a standalone stdio server are not implemented. Compiler diagnostics
currently report the first error, including the source path for imported errors.

## Validation

With Node.js 22 and project dependencies installed:

```sh
pnpm generate-examples # app/examples/examples.ts, from ../examples
pnpm build-lezer       # lezer/parser.js, from lezer/althread.grammar
pnpm typecheck
pnpm check
pnpm check:lsp
pnpm test:lezer
pnpm test:lsp
pnpm build
```

The tests of the WASM package run without a browser: `cargo test -p althread-web`.

`lezer/althread.grammar` is only used for highlighting and indentation. The
language is defined by the parser of the interpreter: when its syntax changes,
update the grammar too. `test:lezer` parses all the programs of `examples/`.

`check:lsp` checks the language service independently of existing type errors in
other parts of the application. Tests cover scope and shadowing, imports and
privacy, member types, incomplete code, references, rename conflicts, UTF-8 compiler
spans versus UTF-16 LSP positions, document versions and worker lifecycle.
