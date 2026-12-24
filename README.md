# Althread

Althread is an open source Promela alternative for modeling and verifying multi-threaded systems.

## Key Features
- Simple modeling of concurrent systems.
- Model checking: every reachable state is explored, to find deadlocks and
  violated properties (`always` invariants and `check` LTL formulas).
- Counterexamples that can be replayed step by step.
- An [online editor](https://althread.github.io/editor), that works entirely in
  the browser.
- Easy-to-learn syntax for beginners.

## Roadmap

- array
- dictionnary
- regex


## Installation
1. Clone the repository: 
   ```
   git clone https://github.com/althread/althread.git
   ```

2. Navigate to the directory and compile :
    ```
    cd althread
    cargo build
    ```

3. Run an example, or check all its possible executions
    ```
    cargo run --release run examples/peterson_mutual_exlusion.alt
    cargo run --release check examples/peterson_mutual_exlusion.alt
    ```
4. run the web interface

    ```
    cd web
    pnpm install
    pnpm build-lezer
    pnpm install-deps
    pnpm build-wasm
    pnpm start
    ```

## Quick Start
Here is a minimal example of modeling a multi-thread system :
```
program A() {
    print("Hello world from A process");
}

main {
    run A();
    print("Hello world from main");
}
```

## Checking a program

`althread-cli check file.alt` explores all the possible executions. It reports
each property separately: the absence of deadlock, the conditions of the
`always` blocks, and the `check` blocks.

| Exit code | Meaning |
| --- | --- |
| 0 | Verified: every state was explored and all the properties hold |
| 1 | Violated: a counterexample is displayed |
| 2 | Invalid arguments |
| 3 | The program has an error |
| 4 | Inconclusive: the state limit was reached |

- A state where every remaining process waits forever is a deadlock, and a
  violation. If it is expected, for example for a server, use
  `--allow-deadlock`.
- `--max-states <n>` changes the state limit (100,000 by default).

## Development

```
cargo test --workspace
cargo clippy --workspace --all-targets
bash test-examples.sh    # the verdict of every program of examples/
cargo bench              # the speed of the model checker
```

The version of Rust is set in `rust-toolchain.toml`, for the CI too, and `rustup`
installs it automatically.

See [`web/README.md`](web/README.md) for the online editor.

## Full Documentation
- Check out the [full documentation](https://althread.github.io/) for more examples, guides and a reference of symbols.

## Sources
- https://www.rust-lang.org/fr
- https://github.com/zesterer/chumsky
- https://docs.rs/clap/latest/clap/
- https://craftinginterpreters.com/contents.html
- https://github.com/tdp2110/crafting-interpreters-rs?tab=readme-ov-file

## License
MIT License. Contributions are welcome !
