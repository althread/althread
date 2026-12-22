// @refresh granular

import { Logo } from "@assets/images/Logo";
import {
	DeleteConfirmationDialog,
	MoveConfirmationDialog,
} from "@components/dialogs/ConfirmationDialogs";
import { LoadExampleDialog } from "@components/dialogs/LoadExampleDialog";
import createEditor from "@components/editor/Editor";
import { EmptyEditor } from "@components/editor/EmptyEditor";
import type { FileSystemEntry } from "@components/fileexplorer/FileExplorer";
import FileTabs from "@components/fileexplorer/FileTabs";
import CheckOptionsMenu from "@components/results/CheckOptionsMenu";
import ResultsPanel, {
	type ResultsLayout,
} from "@components/results/ResultsPanel";
import Sidebar, {
	SidebarTabs,
	type SidebarView,
} from "@components/sidebar/Sidebar";
import Resizable from "@corvu/resizable";
import { INTRO_PROGRAM } from "@examples/intro";
import { createEditorManager } from "@hooks/useEditorManager";
import {
	createExecutionController,
	type ExecutionAction,
} from "@hooks/useExecution";
import { createFileOperationsHandlers } from "@hooks/useFileOperations";
import {
	buildVirtualFileSystem,
	findFileByPath,
	getPathFromId,
} from "@utils/fileSystemUtils";
import { isMac, modKey } from "@utils/platform";
import {
	clearSharedEditorFileFromUrl,
	createShareUrl,
	loadSharedEditorFileFromUrl,
} from "@utils/share";
import {
	contentVersion,
	type EditorTheme,
	isFirstVisit,
	loadEditorTheme,
	loadFileContent,
	loadFileSystem,
	loadSetting,
	STORAGE_KEYS,
	saveEditorTheme,
	saveFileContent,
	saveFileSystem,
	saveSetting,
} from "@utils/storage";
import { workerClient } from "@utils/workerClient";
import {
	batch,
	createEffect,
	createMemo,
	createSignal,
	on,
	onCleanup,
	onMount,
	Show,
	untrack,
} from "solid-js";
import "@components/fileexplorer/FileExplorer.css";
import type { SourceLine } from "./types/vm-state";
import "./theme-overrides.css";
import type { Program } from "./workers/protocol";

// The first execution does not wait for the WASM module.
workerClient.start();

const RUN_SHORTCUT = `${modKey}+Enter`;
const CHECK_SHORTCUT = `${modKey}+Shift+Enter`;
/** How long a notice stays visible, in milliseconds. */
const NOTICE_DURATION = 6000;

/** The files of the dependencies are managed by the package manager. */
const isReadOnly = (path: string) => path.startsWith("deps/");

/** Returns `name.ext`, or `name-2.ext`, `name-3.ext`… if the name is already taken at the root. */
const uniqueFileName = (fileSystem: FileSystemEntry[], fileName: string) => {
	if (!findFileByPath(fileSystem, fileName)) return fileName;
	const dot = fileName.lastIndexOf(".");
	const base = dot > 0 ? fileName.slice(0, dot) : fileName;
	const ext = dot > 0 ? fileName.slice(dot) : "";
	let i = 2;
	while (findFileByPath(fileSystem, `${base}-${i}${ext}`)) i++;
	return `${base}-${i}${ext}`;
};

/** Does `destPath` (a directory path, "" for the root) already contain an entry named `name`? */
const directoryContains = (
	fileSystem: FileSystemEntry[],
	destPath: string,
	name: string,
) => {
	let level: FileSystemEntry[] | undefined = fileSystem;
	for (const part of destPath.split("/").filter(Boolean)) {
		level = level?.find(
			(e) => e.name === part && e.type === "directory",
		)?.children;
		if (!level) return false;
	}
	return level.some((entry) => entry.name === name);
};

interface FileDialogState {
	isOpen: boolean;
	content: string;
	fileName: string;
}
const CLOSED_FILE_DIALOG: FileDialogState = {
	isOpen: false,
	content: "",
	fileName: "",
};

export default function App() {
	const sharedEditorFile = loadSharedEditorFileFromUrl();
	const firstVisit = isFirstVisit();

	const [mockFileSystem, setMockFileSystem] = createSignal<FileSystemEntry[]>(
		loadFileSystem(),
	);
	const [selectedFiles, setSelectedFiles] = createSignal<string[]>([]);
	const [creationError, setCreationError] = createSignal<string | null>(null);
	const [theme, setTheme] = createSignal<EditorTheme>(loadEditorTheme());

	// Global file creation state - shared between FileExplorer and EmptyEditor
	const [globalFileCreation, setGlobalFileCreation] = createSignal<{
		type: "file" | "folder";
		parentPath: string;
	} | null>(null);

	// ---- Sidebar ---------------------------------------------------------------

	const [sidebarView, setSidebarView] = createSignal<SidebarView>(
		firstVisit ? "help" : "explorer",
	);
	const [sidebarCollapsed, setSidebarCollapsed] = createSignal(false);
	let sidebarSize = 0.2;
	let layout!: ReturnType<typeof Resizable.useContext>;
	/** Gives access to the sizes of the panels. */
	const LayoutAccess = () => {
		layout = Resizable.useContext();
		return null;
	};

	const collapseSidebar = () => {
		sidebarSize = layout.sizes()[0];
		layout.setSizes([0, 1]);
		setSidebarCollapsed(true);
	};
	const showSidebarView = (view: SidebarView) => {
		setSidebarView(view);
		if (!sidebarCollapsed()) return;
		layout.setSizes([sidebarSize, 1 - sidebarSize]);
		setSidebarCollapsed(false);
	};

	const selectSidebarTab = (view: SidebarView) => {
		if (!sidebarCollapsed() && sidebarView() === view) collapseSidebar();
		else showSidebarView(view);
	};

	const [resultsLayout, setResultsLayout] = createSignal<ResultsLayout>(
		loadSetting<{ position: ResultsLayout }>(STORAGE_KEYS.RESULTS_LAYOUT, {
			position: "right",
		}).position,
	);
	const toggleResultsLayout = () => {
		const position = resultsLayout() === "right" ? "bottom" : "right";
		setResultsLayout(position);
		saveSetting(STORAGE_KEYS.RESULTS_LAYOUT, { position });
	};

	// ---- Editor ------------------------------------------------------------------

	const pathOf = (entry: FileSystemEntry) =>
		getPathFromId(mockFileSystem(), entry.id) || entry.name;

	const editorManager = createEditorManager(mockFileSystem);
	const { activeFile, openFiles } = editorManager;

	const editor = createEditor({
		theme: theme(),
		load: ({ path }) => loadFileContent(path),
		save: ({ path }, content) => saveFileContent(path, content),
		getWorkspace: () => buildVirtualFileSystem(mockFileSystem()),
		onWorkspaceChange: (files) => {
			for (const [path, content] of Object.entries(files))
				saveFileContent(path, content);
		},
		onNavigate: (path, { line, character }) =>
			openAt(path, line + 1, character + 1),
	});

	// Display the active file, and forget the undo history of the closed ones.
	createEffect(() => {
		const file = activeFile();
		if (file) {
			const path = pathOf(file);
			editor.open({ id: file.id, path, readOnly: isReadOnly(path) });
		} else {
			editor.open(null);
		}
		editor.retain(new Set(openFiles().map(({ id }) => id)));
	});

	// A file can change elsewhere: a symbol is renamed, an example is loaded…
	createEffect(on(contentVersion, () => editor.refresh(), { defer: true }));

	/** Open a file, at a line if there is one. */
	const openAt = (path: string, line?: number, column?: number) => {
		if (!editorManager.openPath(path)) {
			showNotice(`${path} was not found: it was moved or deleted.`);
			return;
		}
		if (line) editor.goTo(line, column);
	};

	const fileOperations = createFileOperationsHandlers(
		mockFileSystem,
		setMockFileSystem,
		setCreationError,
		editorManager.openFile,
		selectedFiles,
		setSelectedFiles,
	);

	const openNewFile = (fileName: string, content: string) =>
		fileOperations.handleNewFile(
			uniqueFileName(mockFileSystem(), fileName),
			"",
			content,
		);

	const isAltFile = () => activeFile()?.name.endsWith(".alt") ?? false;

	// ---- Notices ---------------------------------------------------------------

	const [notice, setNotice] = createSignal<string | null>(null);
	let noticeTimer: ReturnType<typeof setTimeout> | undefined;
	const showNotice = (text: string) => {
		clearTimeout(noticeTimer);
		setNotice(text);
		noticeTimer = setTimeout(() => setNotice(null), NOTICE_DURATION);
	};
	onCleanup(() => clearTimeout(noticeTimer));

	/** Copy a link that opens a copy of the active file. */
	const shareFile = async () => {
		const file = activeFile();
		if (!file) return;
		const content = loadFileContent(pathOf(file));
		const url = createShareUrl({ fileName: file.name, content });
		try {
			await navigator.clipboard.writeText(url);
		} catch {
			// The browser refused the access to the clipboard.
			window.prompt("Copy this link:", url);
			return;
		}
		showNotice(
			/^\s*import\s*[{[]/m.test(content)
				? `Link copied. It contains ${file.name}, but not the files that it imports.`
				: `Link copied. It opens a copy of ${file.name}.`,
		);
	};

	// ---- Execution -------------------------------------------------------------

	const getProgram = (): Program | null => {
		const file = activeFile();
		if (!file || !isAltFile()) return null;
		const filePath = pathOf(file);
		return {
			source: loadFileContent(filePath),
			filePath,
			files: buildVirtualFileSystem(mockFileSystem()),
		};
	};

	const exec = createExecutionController({ getProgram });

	const execute = (action: ExecutionAction) => {
		if (action === "run") exec.run();
		else if (action === "check") exec.check();
		else exec.startSteps();
	};

	/** The lines of the choice that the user points at. */
	const [previewLines, setPreviewLines] = createSignal<SourceLine[] | null>(
		null,
	);
	/** The lines of the transition that the user clicked in the graph. */
	const [edgeLines, setEdgeLines] = createSignal<SourceLine[] | null>(null);

	createEffect(
		on(
			[exec.inspected, exec.stepStatus],
			() =>
				batch(() => {
					setPreviewLines(null);
					setEdgeLines(null);
				}),
			{ defer: true },
		),
	);

	/** The file in which the lines of the result can be highlighted. */
	const highlightedFile = createMemo(() => {
		const file = activeFile();
		if (!file) return null;
		const path = pathOf(file);
		// The lines may have moved since the execution.
		return exec.changedFiles().includes(path) ? null : path;
	});

	// Highlight the next line of each process, or what the user points at.
	createEffect(() => {
		const lines: (SourceLine & { label?: string })[] =
			previewLines() ??
			edgeLines() ??
			(exec.inspected()?.state.locals ?? []).flatMap(
				({ name, pid, location }) =>
					location ? [{ ...location, label: `${name}#${pid}` }] : [],
			);
		const path = highlightedFile();
		editor.highlight(lines.filter(({ file }) => file === path));
	});

	// Follow the process that executed the displayed step.
	createEffect(
		on(exec.inspected, (inspected) => {
			const step = exec.currentStep();
			if (!step || !inspected || exec.pickedState() !== null) return;
			const line =
				inspected.state.locals.find(({ pid }) => pid === step.pid)?.location ??
				step.lines[0];
			if (line && line.file === untrack(highlightedFile))
				editor.revealLine(line.line);
		}),
	);

	const actionTitle = (label: string, shortcut?: string) => {
		if (!activeFile()) return `${label} — open a file first`;
		if (!isAltFile()) return `${label} — only .alt files can be executed`;
		return shortcut ? `${label} (${shortcut})` : label;
	};

	/** The program of the first visit has a problem to find. */
	const isIntroProgram = createMemo(() => {
		contentVersion();
		const file = activeFile();
		return file !== null && loadFileContent(pathOf(file)) === INTRO_PROGRAM;
	});

	// Global shortcuts. Capture phase so that they win over the editor keymap.
	onMount(() => {
		const handler = (e: KeyboardEvent) => {
			const mod = isMac ? e.metaKey : e.ctrlKey;
			if (!mod || e.key !== "Enter" || e.altKey) return;
			e.preventDefault();
			e.stopPropagation();
			execute(e.shiftKey ? "check" : "run");
		};
		window.addEventListener("keydown", handler, true);
		onCleanup(() => window.removeEventListener("keydown", handler, true));
	});

	// ---- Startup -----------------------------------------------------------------

	/** Open main.alt, or the only file, so that the editor is not empty. */
	const openDefaultFile = () => {
		if (activeFile()) return;
		const files = mockFileSystem();
		if (editorManager.openPath("main.alt")) return;
		if (files.length === 1 && files[0].type === "file")
			editorManager.openFile(files[0]);
	};

	onMount(() => {
		if (!sharedEditorFile) {
			openDefaultFile();
			return;
		}
		clearSharedEditorFileFromUrl();
		const { fileName, content } = sharedEditorFile;
		const existing = findFileByPath(mockFileSystem(), fileName);
		if (existing?.type !== "file") {
			openNewFile(fileName, content);
		} else if ([content, INTRO_PROGRAM].includes(loadFileContent(fileName))) {
			// Nothing of the user is lost.
			saveFileContent(fileName, content);
			editorManager.openFile(existing);
		} else {
			setSharedImportDialog({ isOpen: true, content, fileName });
		}
	});

	createEffect(() => saveFileSystem(mockFileSystem()));

	createEffect(() => {
		const currentTheme = theme();
		document.documentElement.dataset.theme = currentTheme;
		document.body.dataset.theme = currentTheme;
		editor.setTheme(currentTheme);
	});

	// ---- Dialogs -----------------------------------------------------------------

	const [moveConfirmation, setMoveConfirmation] = createSignal<{
		isOpen: boolean;
		sourcePaths: string[];
		destPath: string;
		conflictingName: string;
	}>({ isOpen: false, sourcePaths: [], destPath: "", conflictingName: "" });
	const closeMoveDialog = () =>
		setMoveConfirmation({
			isOpen: false,
			sourcePaths: [],
			destPath: "",
			conflictingName: "",
		});

	const [deleteConfirmation, setDeleteConfirmation] = createSignal<{
		isOpen: boolean;
		paths: string[];
	}>({ isOpen: false, paths: [] });

	const [loadExampleDialog, setLoadExampleDialog] =
		createSignal<FileDialogState>(CLOSED_FILE_DIALOG);
	const [sharedImportDialog, setSharedImportDialog] =
		createSignal<FileDialogState>(CLOSED_FILE_DIALOG);

	const handleConfirmedMove = () => {
		const { sourcePaths, destPath, conflictingName } = moveConfirmation();
		for (const sourcePath of sourcePaths) {
			fileOperations.handleMoveWithReplacement(
				sourcePath,
				destPath,
				conflictingName,
			);
		}
		closeMoveDialog();
	};

	const handleConfirmedDelete = () => {
		for (const path of deleteConfirmation().paths) {
			fileOperations.handleDeleteEntry(path);
		}
		setDeleteConfirmation({ isOpen: false, paths: [] });
	};

	/** Load an example. The current file is only replaced if it can contain it. */
	const loadExample = (content: string, fileName: string) => {
		const file = activeFile();
		if (file && isAltFile() && !isReadOnly(pathOf(file)))
			setLoadExampleDialog({ isOpen: true, content, fileName });
		else openNewFile(fileName, content);
	};

	const handleLoadInCurrentFile = () => {
		const { content } = loadExampleDialog();
		setLoadExampleDialog(CLOSED_FILE_DIALOG);
		const file = activeFile();
		if (file) saveFileContent(pathOf(file), content);
	};

	const handleLoadInNewFile = () => {
		const { fileName, content } = loadExampleDialog();
		setLoadExampleDialog(CLOSED_FILE_DIALOG);
		openNewFile(fileName, content);
	};

	const handleReplaceSharedImport = () => {
		const { fileName, content } = sharedImportDialog();
		setSharedImportDialog(CLOSED_FILE_DIALOG);
		saveFileContent(fileName, content);
		editorManager.openPath(fileName);
	};

	const handleSharedImportInNewFile = () => {
		const { fileName, content } = sharedImportDialog();
		setSharedImportDialog(CLOSED_FILE_DIALOG);
		openNewFile(fileName, content);
	};

	const handleCancelSharedImport = () => {
		setSharedImportDialog(CLOSED_FILE_DIALOG);
		openDefaultFile();
	};

	const handleNewFileClick = () => {
		showSidebarView("explorer");
		setGlobalFileCreation({ type: "file", parentPath: "" });
	};

	// ---- Rendering ---------------------------------------------------------------

	const ActionButton = (props: {
		action: ExecutionAction;
		label: string;
		icon: string;
		shortcut?: string;
		primary?: boolean;
	}) => (
		<button
			type="button"
			class="vscode-button"
			classList={{ primary: props.primary }}
			disabled={!isAltFile() || exec.busy() !== null}
			title={actionTitle(props.label, props.shortcut)}
			onClick={() => execute(props.action)}
		>
			<i class={`codicon codicon-${props.icon}`} />
			<span>{props.label}</span>
		</button>
	);

	return (
		<div class="app-shell" data-theme={theme()}>
			<header id="header">
				<div class="brand">
					<Logo />
					<h3>Althread</h3>
				</div>
				<div class="actions">
					<div class="action-group">
						<Show
							when={!exec.busy()}
							fallback={
								<button
									type="button"
									class="vscode-button primary"
									onClick={() => exec.cancel()}
								>
									<i class="codicon codicon-debug-stop" />
									<span>Stop</span>
								</button>
							}
						>
							<ActionButton
								action="run"
								label="Run"
								icon="play"
								shortcut={RUN_SHORTCUT}
								primary
							/>
						</Show>
						<div class="split-button">
							<ActionButton
								action="check"
								label="Check"
								icon="workspace-trusted"
								shortcut={CHECK_SHORTCUT}
							/>
							<CheckOptionsMenu exec={exec} />
						</div>
						<ActionButton action="step" label="Step" icon="debug-step-over" />
					</div>
					<span class="actions-separator" />
					<button
						type="button"
						class="vscode-button icon-only"
						title="Copy a link to this file"
						aria-label="Copy a link to this file"
						disabled={!activeFile()}
						onClick={shareFile}
					>
						<i class="codicon codicon-link" />
					</button>
					<button
						type="button"
						class="vscode-button icon-only"
						title={
							resultsLayout() === "right"
								? "Move the results below the editor"
								: "Move the results to the right of the editor"
						}
						aria-label={
							resultsLayout() === "right"
								? "Move the results below the editor"
								: "Move the results to the right of the editor"
						}
						onClick={toggleResultsLayout}
					>
						<i
							class={`codicon codicon-${resultsLayout() === "right" ? "layout-panel" : "layout-sidebar-right"}`}
						/>
					</button>
					<button
						type="button"
						class="vscode-button icon-only theme-toggle-button"
						title={`Switch to ${theme() === "dark" ? "light" : "dark"} theme`}
						aria-label="Toggle theme"
						onClick={() => {
							const next = theme() === "dark" ? "light" : "dark";
							saveEditorTheme(next);
							setTheme(next);
						}}
					>
						<i class="codicon codicon-color-mode" />
					</button>
				</div>
			</header>

			<div class="content-wrapper">
				<SidebarTabs
					activeView={sidebarView()}
					collapsed={sidebarCollapsed()}
					onSelect={selectSidebarTab}
				/>
				<Resizable id="content">
					<LayoutAccess />
					<Resizable.Panel
						initialSize={0.2}
						minSize={0.12}
						collapsible
						collapsedSize={0}
						onCollapse={() => setSidebarCollapsed(true)}
						onExpand={() => setSidebarCollapsed(false)}
						style={{ overflow: "hidden" }}
					>
						<Show when={!sidebarCollapsed()}>
							<Sidebar
								files={mockFileSystem()}
								onFileSelect={(path) => editorManager.openPath(path)}
								onNewFile={fileOperations.handleNewFile}
								onNewFolder={fileOperations.handleNewFolder}
								onMoveEntry={fileOperations.handleMoveEntry}
								onRenameEntry={fileOperations.handleRenameEntry}
								onDeleteEntry={fileOperations.handleDeleteEntry}
								onCopyEntry={fileOperations.handleCopyEntry}
								onFileUpload={fileOperations.handleFileUpload}
								activeFile={activeFile()}
								getFilePath={pathOf}
								selectedFiles={selectedFiles()}
								onSelectionChange={setSelectedFiles}
								creationError={creationError()}
								setCreationError={setCreationError}
								checkNameConflict={(destPath, name) =>
									directoryContains(mockFileSystem(), destPath, name)
								}
								showConfirmDialog={(sourcePaths, destPath, conflictingName) =>
									setMoveConfirmation({
										isOpen: true,
										sourcePaths,
										destPath,
										conflictingName,
									})
								}
								showDeleteConfirmDialog={(paths) =>
									setDeleteConfirmation({ isOpen: true, paths })
								}
								globalFileCreation={globalFileCreation()}
								setGlobalFileCreation={setGlobalFileCreation}
								setFileSystem={setMockFileSystem}
								onLoadExample={loadExample}
								activeView={sidebarView()}
							/>
						</Show>
					</Resizable.Panel>

					<Resizable.Handle
						class="Resizable-handle"
						aria-label="Resize the sidebar"
					/>

					<Resizable.Panel initialSize={0.8} minSize={0.4} class="main-panel">
						<Resizable
							orientation={
								resultsLayout() === "right" ? "horizontal" : "vertical"
							}
							class="main-layout"
						>
							<Resizable.Panel
								class="editor-panel"
								initialSize={0.58}
								minSize={0.2}
							>
								<FileTabs
									openFiles={openFiles()}
									activeFile={activeFile()}
									getFilePath={pathOf}
									onTabClick={editorManager.openFile}
									onTabClose={editorManager.closeFile}
								/>
								<Show
									when={activeFile() !== null}
									fallback={<EmptyEditor onNewFile={handleNewFileClick} />}
								>
									<div class="editor-instance-wrapper" ref={editor.ref} />
								</Show>
							</Resizable.Panel>

							<Resizable.Handle
								class="Resizable-handle"
								aria-label="Resize the results"
							/>

							<Resizable.Panel
								class="right-panel"
								initialSize={0.42}
								minSize={0.2}
							>
								<ResultsPanel
									exec={exec}
									layout={resultsLayout()}
									theme={theme()}
									canExecute={isAltFile()}
									suggestCheck={isIntroProgram()}
									shortcuts={{ run: RUN_SHORTCUT, check: CHECK_SHORTCUT }}
									onExecute={execute}
									onOpenLine={openAt}
									onPreviewLines={setPreviewLines}
									onEdgeLines={setEdgeLines}
								/>
							</Resizable.Panel>
						</Resizable>
					</Resizable.Panel>
				</Resizable>
			</div>

			<Show when={notice()}>
				<div class="notice" role="status">
					{notice()}
				</div>
			</Show>

			<MoveConfirmationDialog
				isOpen={moveConfirmation().isOpen}
				title="Replace Existing Item"
				message="An item with this name already exists in the destination folder. Do you want to replace it?"
				fileName={moveConfirmation().conflictingName}
				onConfirm={handleConfirmedMove}
				onCancel={closeMoveDialog}
			/>

			<DeleteConfirmationDialog
				isOpen={deleteConfirmation().isOpen}
				paths={deleteConfirmation().paths}
				onConfirm={handleConfirmedDelete}
				onCancel={() => setDeleteConfirmation({ isOpen: false, paths: [] })}
			/>

			<LoadExampleDialog
				isOpen={loadExampleDialog().isOpen}
				detail={`Replace the content of the current file, or open “${loadExampleDialog().fileName}” in a new file.`}
				onLoadInCurrent={handleLoadInCurrentFile}
				onLoadInNew={handleLoadInNewFile}
				onCancel={() => setLoadExampleDialog(CLOSED_FILE_DIALOG)}
			/>

			<LoadExampleDialog
				isOpen={sharedImportDialog().isOpen}
				onLoadInCurrent={handleReplaceSharedImport}
				onLoadInNew={handleSharedImportInNewFile}
				onCancel={handleCancelSharedImport}
				title="Shared Link Import"
				message="A file with the same name already exists. What should the editor do with the shared content?"
				detail={`Replace ${sharedImportDialog().fileName} or create a new file with a unique name.`}
				currentLabel="Replace File"
				newLabel="Create Copy"
			/>
		</div>
	);
}
