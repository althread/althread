/** Minimal edition of `alt.toml`, the description of a package. */

export const createAltToml = (packageName: string, version: string) =>
	`[package]
name = "${packageName}"
version = "${version}"

[dependencies]

[dev-dependencies]

`;

const isSection = (line: string) => line.trim().startsWith("[");

/** The range of lines of the section [dependencies], without its title. */
const dependenciesRange = (lines: string[]): [number, number] | null => {
	const title = lines.findIndex((line) => line.trim() === "[dependencies]");
	if (title < 0) return null;
	const next = lines.findIndex((line, i) => i > title && isSection(line));
	return [title + 1, next < 0 ? lines.length : next];
};

export const parseDependencies = (toml: string): Record<string, string> => {
	const lines = toml.split("\n");
	const dependencies: Record<string, string> = {};
	const unquote = (text: string) => text.trim().replace(/^"+|"+$/g, "");
	for (const line of lines.slice(...(dependenciesRange(lines) ?? [0, 0]))) {
		const equal = line.indexOf("=");
		if (equal < 0 || line.trim().startsWith("#")) continue;
		dependencies[unquote(line.slice(0, equal))] = unquote(
			line.slice(equal + 1),
		);
	}
	return dependencies;
};

export const addDependency = (
	toml: string,
	packageName: string,
	version: string,
): string => {
	const lines = toml.split("\n");
	const range = dependenciesRange(lines);
	if (!range) throw new Error("No [dependencies] section found in alt.toml");
	lines.splice(range[1], 0, `"${packageName}" = "${version}"`);
	return lines.join("\n");
};

/** Accepts `name` and `host/user/repository`. */
export const isValidPackageName = (name: string): boolean => {
	if (!name.includes("/")) return name !== "" && !name.includes(" ");
	const parts = name.split("/");
	return parts.length >= 3 && parts.every((part) => part !== "");
};
