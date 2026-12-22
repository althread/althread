import type { FileSystemEntry } from "@components/fileexplorer/FileExplorer";
import { INTRO_PROGRAM } from "@examples/intro";
import { createSignal } from "solid-js";

export const STORAGE_KEYS = {
	FILE_SYSTEM: "althread-file-system",
	FILE_CONTENT_PREFIX: "althread-file-content-",
	EDITOR_THEME: "althread-editor-theme",
	OPEN_FILES: "althread-open-files",
	RESULTS_LAYOUT: "althread-results-layout",
	CHECK_OPTIONS: "althread-check-options",
};

const [contentVersion, setContentVersion] = createSignal(0);

/** Changes each time the content of a file is saved. */
export { contentVersion };

/** True if nothing was saved by a previous visit. */
export const isFirstVisit = () =>
	localStorage.getItem(STORAGE_KEYS.FILE_SYSTEM) === null;

/** Read a value saved as JSON, or return the fallback if there is none. */
export const loadSetting = <T extends object>(key: string, fallback: T): T => {
	try {
		const value = JSON.parse(localStorage.getItem(key) ?? "null");
		return value && typeof value === "object"
			? { ...fallback, ...value }
			: fallback;
	} catch {
		return fallback;
	}
};

export const saveSetting = (key: string, value: object) =>
	localStorage.setItem(key, JSON.stringify(value));

export type EditorTheme = "dark" | "light";

export const saveFileSystem = (fileSystem: FileSystemEntry[]) => {
	localStorage.setItem(STORAGE_KEYS.FILE_SYSTEM, JSON.stringify(fileSystem));
};

export const loadFileSystem = (): FileSystemEntry[] => {
	const stored = localStorage.getItem(STORAGE_KEYS.FILE_SYSTEM);

	// Helper to add unique IDs to entries if they don't have them
	const addIds = (entries: any[]): FileSystemEntry[] => {
		return entries.map((entry) => ({
			...entry,
			id: entry.id || crypto.randomUUID(),
			children: entry.children ? addIds(entry.children) : undefined,
		}));
	};

	if (stored) {
		try {
			const parsed = JSON.parse(stored);
			if (Array.isArray(parsed)) {
				return addIds(parsed);
			}
		} catch (error) {
			console.warn("Invalid file system in localStorage, resetting:", error);
		}
	}
	// Default file system if nothing stored
	return addIds([{ name: "main.alt", type: "file" }]);
};

export const saveFileContent = (fileName: string, content: string) => {
	localStorage.setItem(STORAGE_KEYS.FILE_CONTENT_PREFIX + fileName, content);
	setContentVersion((version) => version + 1);
};

export const loadFileContent = (fileName: string): string => {
	const content = localStorage.getItem(
		STORAGE_KEYS.FILE_CONTENT_PREFIX + fileName,
	);
	if (content !== null) {
		return content;
	}

	// The first visit starts with a program worth checking.
	if (fileName === "main.alt") {
		localStorage.setItem(
			STORAGE_KEYS.FILE_CONTENT_PREFIX + fileName,
			INTRO_PROGRAM,
		);
		return INTRO_PROGRAM;
	}

	return "// New file\n";
};

export const getDefaultContentForFile = (fileName: string): string => {
	const extension = fileName.split(".").pop()?.toLowerCase();

	switch (extension) {
		case "js":
		case "jsx":
			return '// JavaScript file\nconsole.log("Hello, World!");';
		case "ts":
		case "tsx":
			return '// TypeScript file\nconsole.log("Hello, World!");';
		case "py":
			return '# Python file\nprint("Hello, World!")';
		case "html":
			return "<!DOCTYPE html>\n<html>\n<head>\n    <title>Document</title>\n</head>\n<body>\n    \n</body>\n</html>";
		case "css":
			return "/* CSS file */\nbody {\n    margin: 0;\n    padding: 0;\n}";
		case "json":
			return '{\n    "name": "example",\n    "version": "1.0.0"\n}';
		case "md":
			return "# Markdown File\n\nThis is a markdown document.";
		case "alt":
			return "// Althread file\n\nmain {\n\n}\n";
		default:
			return "// New file\n";
	}
};

export const saveEditorTheme = (theme: EditorTheme) => {
	localStorage.setItem(STORAGE_KEYS.EDITOR_THEME, theme);
};

export const loadEditorTheme = (): EditorTheme => {
	const stored = localStorage.getItem(STORAGE_KEYS.EDITOR_THEME);
	if (stored === "light" || stored === "dark") return stored;
	// No explicit choice yet: follow the operating system preference.
	return window.matchMedia?.("(prefers-color-scheme: light)").matches
		? "light"
		: "dark";
};
