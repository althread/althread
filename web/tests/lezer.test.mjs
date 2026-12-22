import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { parser } from "../lezer/parser.js";

// The syntax of the language is defined twice: by the parser of the interpreter,
// and by the grammar that colors the code in the editor. The interpreter checks
// the examples in its own tests.

const examples = new URL("../../examples/", import.meta.url);

/** The source lines that the grammar does not recognize. */
function syntaxErrors(source) {
	const errors = [];
	parser.parse(source).iterate({
		enter(node) {
			if (!node.type.isError) return;
			const before = source.slice(0, node.from).split("\n");
			const line = source.split("\n")[before.length - 1];
			errors.push(`line ${before.length}: ${line.trim()}`);
		},
	});
	return [...new Set(errors)];
}

for (const file of readdirSync(examples).sort()) {
	if (!file.endsWith(".alt")) continue;
	test(`the grammar of the editor accepts ${file}`, () => {
		const source = readFileSync(new URL(file, examples), "utf8");
		assert.deepEqual(syntaxErrors(source), []);
	});
}

test("the grammar of the editor accepts every form of import", () => {
	const source = `import {
		math;
		cool/fib as fibonacci;
		github.com/some-user/list-2/loop;
	}
	main { print(fibonacci.N); }`;
	assert.deepEqual(syntaxErrors(source), []);
});

test("the grammar of the editor recognizes errors", () => {
	assert.equal(syntaxErrors("import { a, b } main { }").length, 1);
	assert.equal(syntaxErrors("main { let x = ; }").length, 1);
});
