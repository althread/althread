import type { Literal } from "../types/vm-state";

/** The text of a value, as written in a program. */
export const literalText = (value: Literal): string => {
	switch (value.type) {
		case "Null":
			return "null";
		case "String":
			return `"${value.value}"`;
		case "Tuple":
			return `(${value.value.map(literalText).join(", ")})`;
		case "List":
			return `[${value.value.map(literalText).join(", ")}]`;
		case "Process":
			return `${value.value[0]}#${value.value[1]}`;
		default:
			return String(value.value);
	}
};
