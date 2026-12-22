import {
	autocompletion,
	closeBrackets,
	closeBracketsKeymap,
	completionKeymap,
} from "@codemirror/autocomplete";
import {
	defaultKeymap,
	history,
	historyKeymap,
	indentWithTab,
	toggleComment,
} from "@codemirror/commands";
import {
	bracketMatching,
	foldGutter,
	foldKeymap,
	indentOnInput,
} from "@codemirror/language";
import { lintGutter, lintKeymap } from "@codemirror/lint";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import {
	Compartment,
	EditorState,
	type Extension,
	type Range,
	StateEffect,
	StateField,
} from "@codemirror/state";
import {
	crosshairCursor,
	Decoration,
	type DecorationSet,
	drawSelection,
	dropCursor,
	EditorView,
	highlightActiveLine,
	highlightActiveLineGutter,
	highlightSpecialChars,
	keymap,
	lineNumbers,
	rectangularSelection,
	WidgetType,
} from "@codemirror/view";
import { createSignal, onCleanup } from "solid-js";
import type { LanguageOptions } from "../../lsp/extension";
import {
	type CodeEditorTheme,
	createCustomSyntaxHighlighting,
} from "./custom-style";
import editor_lang, { exampleLanguage } from "./editor-lang";

const fileExtension = (filePath: string) =>
	filePath.split(".").pop()?.toLowerCase() ?? "";

const isAlthreadFile = (filePath: string) => fileExtension(filePath) === "alt";

/**
 * Highlighting for non-Althread files. The language packages are loaded on
 * demand so that they are not part of the main bundle.
 */
const loadOtherLanguage = async (filePath: string): Promise<Extension> => {
	const extension = fileExtension(filePath);
	switch (extension) {
		case "js":
		case "jsx":
		case "ts":
		case "tsx":
			return (await import("@codemirror/lang-javascript")).javascript({
				jsx: extension.endsWith("x"),
				typescript: extension.startsWith("ts"),
			});
		case "css":
			return (await import("@codemirror/lang-css")).css();
		case "html":
		case "htm":
			return (await import("@codemirror/lang-html")).html();
		case "json":
			return (await import("@codemirror/lang-json")).json();
		case "md":
		case "markdown":
			return (await import("@codemirror/lang-markdown")).markdown();
		case "py":
			return (await import("@codemirror/lang-python")).python();
		case "rs":
			return (await import("@codemirror/lang-rust")).rust();
		case "cpp":
		case "cc":
		case "cxx":
		case "c":
		case "h":
		case "hpp":
			return (await import("@codemirror/lang-cpp")).cpp();
		default:
			return []; // plain text
	}
};

// Define effect for highlighting lines
const addHighlightEffect = StateEffect.define<HighlightedLine[]>();
const clearHighlightEffect = StateEffect.define<null>();

class ProcessBadgeWidget extends WidgetType {
	constructor(readonly label: string) {
		super();
	}
	eq(other: ProcessBadgeWidget) {
		return other.label === this.label;
	}
	toDOM() {
		const span = document.createElement("span");
		span.className = "cm-process-badge";
		span.textContent = this.label;
		return span;
	}
}

// Define state field for line highlights
const highlightField = StateField.define<DecorationSet>({
	create() {
		return Decoration.none;
	},
	update(highlights, tr) {
		highlights = highlights.map(tr.changes);
		for (const effect of tr.effects) {
			if (effect.is(addHighlightEffect)) {
				const specs = effect.value;
				const decorations: Range<Decoration>[] = [];

				// Group labels by line
				const lineLabels = new Map<number, string[]>();
				for (const spec of specs) {
					if (!lineLabels.has(spec.line)) lineLabels.set(spec.line, []);
					if (spec.label) lineLabels.get(spec.line)!.push(spec.label);
				}

				// Sort lines
				const sortedLines = Array.from(lineLabels.keys()).sort((a, b) => a - b);

				for (const lineNum of sortedLines) {
					if (lineNum > 0 && lineNum <= tr.state.doc.lines) {
						const line = tr.state.doc.line(lineNum);

						// Background Highlight
						decorations.push(
							Decoration.line({ class: "cm-exec-line" }).range(line.from),
						);

						// Badge Widget (at the end of the line)
						const labels = lineLabels.get(lineNum)!;
						if (labels.length > 0) {
							decorations.push(
								Decoration.widget({
									widget: new ProcessBadgeWidget(labels.join(", ")),
									side: 1, // After content
								}).range(line.to),
							);
						}
					}
				}
				highlights = Decoration.set(
					decorations.sort((a, b) => a.from - b.from),
				);
			} else if (effect.is(clearHighlightEffect)) {
				highlights = Decoration.none;
			}
		}
		return highlights;
	},
	provide: (f) => EditorView.decorations.from(f),
});

const basicSetup: Extension = (() => [
	lineNumbers(),
	highlightActiveLineGutter(),
	highlightSpecialChars(),
	history(),
	foldGutter(), // This should be available for all languages
	drawSelection(),
	dropCursor(),
	EditorState.allowMultipleSelections.of(true),
	indentOnInput(),
	bracketMatching(),
	closeBrackets(),
	autocompletion(),
	rectangularSelection(),
	crosshairCursor(),
	highlightActiveLine(),
	highlightSelectionMatches(),
	keymap.of([
		...closeBracketsKeymap,
		...defaultKeymap,
		...searchKeymap,
		...historyKeymap,
		...foldKeymap,
		...completionKeymap,
		...lintKeymap, // Keep this for all languages, but only add actual linter for .alt
	]),
])();

const editorPalettes = {
	dark: {
		text: "#c9d1d9",
		background: "#1e1e1e",
		gutterText: "#5a5f69",
		gutterActiveText: "#c9d1d9",
		activeLine: "rgba(255, 255, 255, 0.035)",
		caret: "#f0a24b",
		selection: "rgba(64, 120, 192, 0.45)",
		selectionFocused: "rgba(64, 120, 192, 0.55)",
		selectionMatch: "rgba(255, 217, 102, 0.12)",
		tooltipBg: "#252526",
		tooltipText: "#dddddd",
		tooltipBorder: "#3c3c3c",
		completionSelected: "#04395e",
		completionSelectedText: "#ffffff",
		execLine: "rgba(232, 146, 52, 0.16)",
		execBorder: "#e89234",
		badgeBg: "rgba(232, 146, 52, 0.22)",
		badgeText: "#f5b56a",
		foldMarker: "#6b707a",
	},
	light: {
		text: "#2f3441",
		background: "#fbf6ee",
		gutterText: "#b0a493",
		gutterActiveText: "#4a3d2f",
		activeLine: "rgba(160, 120, 70, 0.07)",
		caret: "#c96f1a",
		selection: "rgba(245, 184, 96, 0.35)",
		selectionFocused: "rgba(245, 184, 96, 0.45)",
		selectionMatch: "rgba(209, 136, 38, 0.15)",
		tooltipBg: "#fffaf2",
		tooltipText: "#2f3441",
		tooltipBorder: "#dccfbf",
		completionSelected: "#f1dfc4",
		completionSelectedText: "#2a1f14",
		execLine: "rgba(214, 125, 30, 0.14)",
		execBorder: "#d67d1e",
		badgeBg: "rgba(201, 111, 26, 0.14)",
		badgeText: "#9a4f0c",
		foldMarker: "#b0a493",
	},
} as const;

const createEditorTheme = (theme: CodeEditorTheme) => {
	const isDark = theme === "dark";
	const c = editorPalettes[theme];

	return EditorView.theme(
		{
			"&": {
				color: c.text,
				backgroundColor: c.background,
				fontSize: "13.5px",
			},
			"&.cm-focused": {
				outline: "none",
			},
			".cm-scroller": {
				fontFamily: "var(--app-font-mono)",
				lineHeight: "1.65",
				fontVariantLigatures: "contextual",
			},
			".cm-content": {
				caretColor: c.caret,
				padding: "10px 0 40px",
			},
			".cm-line": {
				padding: "0 16px 0 6px",
			},
			".cm-cursor, .cm-dropCursor": {
				borderLeft: `2px solid ${c.caret}`,
			},
			"&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground":
				{
					backgroundColor: `${c.selectionFocused} !important`,
				},
			".cm-selectionBackground": {
				backgroundColor: `${c.selection} !important`,
			},
			".cm-content ::selection": {
				backgroundColor: c.selectionFocused,
			},
			".cm-activeLine": {
				backgroundColor: c.activeLine,
			},
			".cm-selectionMatch": {
				backgroundColor: c.selectionMatch,
				borderRadius: "2px",
			},
			".cm-selectionMatch.cm-selectionMatch-main": {
				backgroundColor: "transparent",
			},
			".cm-matchingBracket, &.cm-focused .cm-matchingBracket": {
				backgroundColor: "transparent",
				outline: `1px solid ${isDark ? "rgba(255,255,255,0.25)" : "rgba(90,60,30,0.3)"}`,
				borderRadius: "2px",
			},
			".cm-gutters": {
				backgroundColor: c.background,
				color: c.gutterText,
				border: "none",
				paddingLeft: "8px",
			},
			".cm-lineNumbers .cm-gutterElement": {
				minWidth: "28px",
				padding: "0 4px 0 0",
				textAlign: "right",
				fontVariantNumeric: "tabular-nums",
			},
			".cm-activeLineGutter": {
				backgroundColor: "transparent",
				color: c.gutterActiveText,
			},
			".cm-foldGutter .cm-gutterElement": {
				width: "14px",
				color: c.foldMarker,
				opacity: "0",
				transition: "opacity 0.15s",
				cursor: "pointer",
			},
			".cm-gutters:hover .cm-foldGutter .cm-gutterElement": {
				opacity: "1",
			},
			".cm-lintGutter": {
				width: "12px",
			},
			".cm-tooltip": {
				backgroundColor: c.tooltipBg,
				color: c.tooltipText,
				border: `1px solid ${c.tooltipBorder}`,
				borderRadius: "6px",
				boxShadow: isDark
					? "0 6px 20px rgba(0, 0, 0, 0.45)"
					: "0 6px 20px rgba(121, 89, 46, 0.16)",
				overflow: "hidden",
			},
			".cm-tooltip-autocomplete > ul": {
				fontFamily: "var(--app-font-mono)",
				fontSize: "12.5px",
				padding: "4px",
			},
			".cm-tooltip-autocomplete > ul > li": {
				borderRadius: "4px",
				padding: "2px 8px !important",
			},
			".cm-tooltip-autocomplete ul li[aria-selected]": {
				backgroundColor: c.completionSelected,
				color: c.completionSelectedText,
			},
			".cm-panels": {
				backgroundColor: c.tooltipBg,
				color: c.tooltipText,
			},
			".cm-panels.cm-panels-bottom": {
				borderTop: `1px solid ${c.tooltipBorder}`,
			},
			// Lines executed by the selected step / state.
			".cm-exec-line": {
				backgroundColor: c.execLine,
				boxShadow: `inset 3px 0 0 ${c.execBorder}`,
			},
			".cm-process-badge": {
				backgroundColor: c.badgeBg,
				color: c.badgeText,
				borderRadius: "999px",
				padding: "0 7px",
				fontFamily: "var(--app-font-ui)",
				fontSize: "10.5px",
				fontWeight: "600",
				lineHeight: "16px",
				marginLeft: "12px",
				verticalAlign: "1px",
				display: "inline-block",
			},
		},
		{ dark: isDark },
	);
};

/** A file shown in the editor. */
export interface EditorDocument {
	/** Identifies the undo history: it does not change when the file moves. */
	id: string;
	path: string;
	readOnly: boolean;
}

export interface HighlightedLine {
	line: number;
	label?: string;
}

interface EditorOptions {
	theme: CodeEditorTheme;
	/** Returns the saved content of a file. */
	load: (document: EditorDocument) => string;
	/** Called each time the content changes. */
	save: (document: EditorDocument, content: string) => void;
	getWorkspace?: LanguageOptions["getWorkspace"];
	onNavigate?: LanguageOptions["onNavigate"];
	onWorkspaceChange?: LanguageOptions["onWorkspaceChange"];
}

/** What is kept of a file while another one is displayed. */
interface EditorSession {
	state: EditorState;
	scroll: StateEffect<unknown>;
}

const languageCompartment = new Compartment();
const readOnlyCompartment = new Compartment();
const themeCompartment = new Compartment();

const themeExtension = (theme: CodeEditorTheme): Extension => [
	createEditorTheme(theme),
	createCustomSyntaxHighlighting(theme),
];

/**
 * An editor for several files. Each file has its own undo history, selection and
 * scroll position.
 */
const createEditor = (options: EditorOptions) => {
	const [view, setView] = createSignal<EditorView | null>(null);
	const sessions = new Map<string, EditorSession>();
	let current: EditorDocument | null = null;
	let theme = options.theme;

	const createState = (content: string) =>
		EditorState.create({
			doc: content,
			extensions: [
				basicSetup,
				keymap.of([
					indentWithTab,
					{ key: "Mod-/", run: toggleComment },
					// Files are saved while typing: do not open the browser's dialog.
					{ key: "Mod-s", preventDefault: true, run: () => true },
				]),
				themeCompartment.of([]),
				languageCompartment.of([]),
				readOnlyCompartment.of([]),
				lintGutter(),
				highlightField,
				EditorView.updateListener.of((update) => {
					if (update.docChanged && current)
						options.save(current, update.state.doc.toString());
				}),
			],
		});

	/** Remember the state of the displayed file. */
	const suspend = () => {
		const editorView = view();
		if (!editorView || !current) return;
		sessions.set(current.id, {
			state: editorView.state,
			scroll: editorView.scrollSnapshot(),
		});
	};

	/** The part to replace to obtain `content`, if any. It keeps the cursor in place. */
	const replacement = (state: EditorState, content: string) => {
		const text = state.doc.toString();
		if (text === content) return undefined;
		const shortest = Math.min(text.length, content.length);
		let start = 0;
		while (start < shortest && text[start] === content[start]) start++;
		let end = 0;
		while (
			end < shortest - start &&
			text[text.length - 1 - end] === content[content.length - 1 - end]
		)
			end++;
		return {
			from: start,
			to: text.length - end,
			insert: content.slice(start, content.length - end),
		};
	};

	const display = (editorView: EditorView, file: EditorDocument) => {
		const session = sessions.get(file.id);
		const content = options.load(file);
		const state = session?.state ?? createState(content);
		const isAlthread = isAlthreadFile(file.path);
		editorView.setState(
			state.update({
				// The file may have changed elsewhere, e.g. when a symbol is renamed.
				changes: replacement(state, content),
				effects: [
					clearHighlightEffect.of(null),
					themeCompartment.reconfigure(themeExtension(theme)),
					readOnlyCompartment.reconfigure(
						file.readOnly ? EditorState.readOnly.of(true) : [],
					),
					languageCompartment.reconfigure(
						isAlthread
							? editor_lang({
									filePath: file.path,
									getWorkspace: options.getWorkspace,
									onNavigate: options.onNavigate,
									onWorkspaceChange: options.onWorkspaceChange,
								})
							: [], // Plain text until the language package is loaded.
					),
				],
			}).state,
		);
		if (session) editorView.dispatch({ effects: session.scroll });
		if (isAlthread) return;
		loadOtherLanguage(file.path)
			.then((language) => {
				if (current !== file || view() !== editorView) return;
				editorView.dispatch({
					effects: languageCompartment.reconfigure(language),
				});
			})
			.catch((error) =>
				console.warn(`Could not load highlighting for ${file.path}`, error),
			);
	};

	/** Display a file, or nothing. The file can be opened before the editor is mounted. */
	const open = (file: EditorDocument | null) => {
		if (
			file &&
			current?.id === file.id &&
			current.path === file.path &&
			current.readOnly === file.readOnly
		)
			return;
		suspend();
		current = file;
		const editorView = view();
		if (editorView && file) display(editorView, file);
	};

	/** Forget the undo history of the files that are not in `ids`. */
	const retain = (ids: Set<string>) => {
		for (const id of sessions.keys()) if (!ids.has(id)) sessions.delete(id);
	};

	/** Update the displayed file if its saved content changed elsewhere. */
	const refresh = () => {
		const editorView = view();
		if (!editorView || !current) return;
		const changes = replacement(editorView.state, options.load(current));
		if (changes) editorView.dispatch({ changes });
	};

	/** Mount the editor. To be used as the `ref` of its container. */
	const ref = (container: HTMLElement) => {
		const editorView = new EditorView({ parent: container });
		setView(editorView);
		if (current) display(editorView, current);
		onCleanup(() => {
			suspend();
			editorView.destroy();
			setView(null);
		});
	};

	const highlight = (lines: HighlightedLine[]) => {
		view()?.dispatch({
			effects:
				lines.length > 0
					? addHighlightEffect.of(lines)
					: clearHighlightEffect.of(null),
		});
	};

	/** Make a line visible, without moving the cursor. */
	const revealLine = (line: number) => {
		const editorView = view();
		if (!editorView || line < 1 || line > editorView.state.doc.lines) return;
		editorView.dispatch({
			effects: EditorView.scrollIntoView(editorView.state.doc.line(line).from, {
				y: "nearest",
				yMargin: 40,
			}),
		});
	};

	/** Move the cursor to a position. The line and the column start from 1. */
	const goTo = (line: number, column = 1) => {
		const editorView = view();
		if (!editorView) return;
		const { doc } = editorView.state;
		const target = doc.line(Math.max(1, Math.min(line, doc.lines)));
		editorView.dispatch({
			selection: {
				anchor: Math.min(target.from + Math.max(0, column - 1), target.to),
			},
			scrollIntoView: true,
		});
		editorView.focus();
	};

	const setTheme = (next: CodeEditorTheme) => {
		theme = next;
		view()?.dispatch({
			effects: themeCompartment.reconfigure(themeExtension(next)),
		});
	};

	return {
		ref,
		open,
		retain,
		refresh,
		highlight,
		revealLine,
		goTo,
		setTheme,
		content: () => view()?.state.doc.toString() ?? null,
	};
};

export type CodeEditor = ReturnType<typeof createEditor>;

export default createEditor;

/** A read-only code sample, without the language service. */
export const createCodeSample = (
	container: HTMLElement,
	code: string,
	theme: CodeEditorTheme,
) => {
	const view = new EditorView({
		parent: container,
		state: EditorState.create({
			doc: code,
			extensions: [
				lineNumbers(),
				highlightSpecialChars(),
				EditorState.readOnly.of(true),
				themeCompartment.of(themeExtension(theme)),
				exampleLanguage,
			],
		}),
	});
	return {
		destroy: () => view.destroy(),
		setTheme: (next: CodeEditorTheme) =>
			view.dispatch({
				effects: themeCompartment.reconfigure(themeExtension(next)),
			}),
	};
};
