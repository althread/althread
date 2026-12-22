/** The program opened at the first visit: a race condition that "Check" finds. */
export const INTRO_PROGRAM = `// Two processes increment the same counter.
// Can an increment be lost? Press "Check" to try every interleaving.

shared {
    let Counter = 0;
    let Finished = 0;
}

program Increment() {
    let value = Counter;
    Counter = value + 1;
    @ { Finished = Finished + 1; }
}

main {
    run Increment();
    run Increment();
}

always {
    Finished < 2 || Counter == 2;
}
`;
