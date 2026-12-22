---
sidebar_position: 6
---

# Verification and Tests

Althread allows you to formally verify the behavior of your programs. There are two ways to write properties: simple invariants and Linear Temporal Logic (LTL). Deadlocks are detected automatically.

## Simple Invariants

The `always` block allows you to define simple properties on the global state of the program, which must always be true, in all reachable states.

Example:
```althread
shared {
    let X: int = 0;
}

program A() {
    X = X + 1;
}

always {
    X >= 0;
}
```

:::info
Here, the `always` block verifies that the shared variable `X` is always greater than or equal to 0. It is not possible to access local variables of processes.
:::

## Linear Temporal Logic (LTL)

For more complex properties involving time and causality (e.g., "if I make a request, I always get a response later"), Althread offers the `check` block.

The `check` block contains an LTL (Linear Temporal Logic) formula.

### LTL Operators

| Operator | Althread Syntax | Description |
|-----------|------------------|-------------|
| Always | `always ( P )` | P must be true now and for the entire future. |
| Eventually | `eventually ( P )` | P must be true at some point (now or later). |
| Until | `( P ) until ( Q )` | P must be true until Q becomes true (Q must happen). |
| Implication | `if P { Q }` | If P is true, then Q must be true. |

### Formula Examples

**Safety:** "Two lights are never green at the same time"
```althread
check {
    always (Light1_red || Light2_red);
}
```

**Liveness:** "If the light is red, it will eventually turn green"
```althread
check {
    always ( if (Light == RED) { eventually (Light == GREEN) } );
}
```

**Response:** "Every request receives a response"
```althread
check {
    always ( if Request { eventually Response } );
}
```

## Deadlocks

The verification also looks for deadlocks: you do not have to write a property for that. There is a deadlock when at least one process has not ended, and all the remaining processes wait for a condition or a message that will never come.

In this example, each process can take one resource, then wait forever for the other one:

```althread
shared {
    let A = false;
    let B = false;
}

program First() {
    await !A;
    A = true;
    await !B;
    B = true;
    A = false;
    B = false;
}

program Second() {
    await !B;
    B = true;
    await !A;
    A = true;
    B = false;
    A = false;
}

main {
    run First();
    run Second();
}
```

The verification tells which processes are blocked, and what they wait for:

```
✗ Property violated: no deadlock
...
Deadlock: every remaining process is blocked
- First#1 at line 9 waits for shared variable `B`
- Second#2 at line 18 waits for shared variable `A`
If these processes are meant to wait forever, use --allow-deadlock.
```

In some systems, it is normal that processes wait forever, for example a server that waits for requests. In this case, use the `--allow-deadlock` option on the command line, or uncheck "Report deadlocks" in the options of the **Check** button of the online editor.

## Result of the Verification

Use the **Check** button of the online editor, or the command:

```
./target/release/althread-cli check file.alt
```

Each property (the absence of deadlock, the conditions of the `always` blocks and the `check` blocks) has its own result. The global result is one of these:

| Result | Meaning | Exit code |
|--------|---------|-----------|
| Verified | All the reachable states were explored, and all the properties hold. | 0 |
| Violated | A property does not hold. A counterexample, which is the execution that leads to the problem, is displayed. | 1 |
| Inconclusive | The limit on the number of states was reached before a problem was found: nothing is proven. | 4 |

The exit code is 2 if the arguments are invalid, and 3 if the program contains an error.

The limit is 100,000 states by default. Change it with the `--max-states <number>` option, or in the options of the **Check** button. If the verification is inconclusive, you can increase the limit, or make the model smaller (fewer processes, smaller counters), because the number of states grows very fast with the number of processes.

## Structure of a Verification Project

It is recommended to group your properties into multiple `check` blocks to isolate issues.

```althread
check {
    // Critical property
    always ( X > 0 );
}

check {
    // Fairness property
    always ( if Request { eventually Response } );
}
```

:::tip Assert Function
For imperative checks within process code, see the documentation for the [`assert()` function](../api/built-in-functions.md).
:::
