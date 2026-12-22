---
sidebar_position: 6
---

# Debugging

A concurrent program can work almost every time, and fail only for one particular order of execution. This page presents the tools that help you find this order and understand it.

## In the Online Editor

The editor has three ways to execute the open file:

| Button | Shortcut | Effect |
|--------|----------|--------|
| **Run** | `Ctrl`/`Cmd` + `Enter` | Executes the program once, in a random order. |
| **Check** | `Ctrl`/`Cmd` + `Shift` + `Enter` | Tries every possible order, to find deadlocks and violated properties. See [Verification and Tests](./test.md). |
| **Step** | | You choose which process goes forward at each step. |

### Replaying an Execution

After an execution, or when the verification finds a counterexample, a timeline lets you move from one step to another, with the mouse or with the `←` and `→` keys. The lines executed by the step are highlighted in the code, and the tabs show the same step:

- **Console**: what the program printed.
- **Execution**: the list of steps, with the process that went forward.
- **Messages**: the messages that each process sent and received.
- **States**: the shared variables, the messages in flight and the local variables of each process. After a verification, the graph of the states is also displayed: click a state to inspect it, or a transition to see the executed lines.

If the counterexample is an infinite execution, the timeline shows which steps repeat.

### Executing Step by Step

With **Step**, the **Next step** tab lists the processes that can go forward and the messages that can be delivered. Click a choice or type its number (`1` to `9`), and use `Backspace` to undo the last step.

## On the Command Line

- `run --debug` displays the lines executed by the processes, and `run --verbose` the state of each process.
- `run --seed <seed>` replays the same execution every time.
- `run --interactive` lets you choose the process that goes forward.
- `random-search` tries many random executions, and gives the seed of the first one that fails. Then, use this seed with `run --seed`.
- `check` displays the steps of the counterexample.

The options are described in the section [Installation](./getting-started/installation.md).
