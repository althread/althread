import type { FileSystemEntry } from "@components/fileexplorer/FileExplorer";
import FileExplorer from "@components/fileexplorer/FileExplorer";
import type { SearchResult } from "@components/search/SearchView";
import SearchView from "@components/search/SearchView";
import { isMac, modKey } from "@utils/platform";
import { loadFileContent } from "@utils/storage";
import { For, onCleanup, onMount, Show } from "solid-js";
import HelpView from "./HelpView";
import PackageManagerView from "./PackageManagerView";
import "./Sidebar.css";

export type SidebarView = "explorer" | "search" | "packages" | "help";

interface SidebarProps {
	// File Explorer props
	files: FileSystemEntry[];
	onFileSelect: (path: string, isMultiSelect?: boolean) => void;
	onNewFile: (name: string, targetPath?: string) => void;
	onNewFolder: (name: string, targetPath?: string) => void;
	onMoveEntry: (sourcePath: string, destPath: string) => void;
	onFileUpload: (files: File[], destPath: string) => void;
	onRenameEntry: (oldPath: string, newName: string) => void;
	onDeleteEntry: (path: string) => void;
	onCopyEntry: (sourcePath: string, destPath: string, newName: string) => void;
	getFilePath: (entry: FileSystemEntry) => string;
	activeFile: FileSystemEntry | null;
	selectedFiles: string[];
	onSelectionChange: (selected: string[]) => void;
	creationError?: string | null;
	setCreationError?: (msg: string | null) => void;
	checkNameConflict?: (destPath: string, movingName: string) => boolean;
	showConfirmDialog?: (
		sourcePaths: string[],
		destPath: string,
		conflictingName: string,
	) => void;
	showDeleteConfirmDialog?: (paths: string[]) => void;
	globalFileCreation?: { type: "file" | "folder"; parentPath: string } | null;
	setGlobalFileCreation?: (
		creation: { type: "file" | "folder"; parentPath: string } | null,
	) => void;

	// Package Manager props
	setFileSystem: (fs: FileSystemEntry[]) => void;

	// Help View props
	onLoadExample?: (content: string, fileName: string) => void;

	activeView: SidebarView;
}

const VIEWS: {
	view: SidebarView;
	label: string;
	icon: string;
	key: string;
}[] = [
	{ view: "explorer", label: "File explorer", icon: "files", key: "E" },
	{ view: "search", label: "Search", icon: "search", key: "F" },
	{ view: "packages", label: "Package manager", icon: "package", key: "P" },
	{ view: "help", label: "Help and examples", icon: "question", key: "I" },
];

/** The icons that select the view of the sidebar. They are always visible. */
export function SidebarTabs(props: {
	activeView: SidebarView;
	collapsed: boolean;
	onSelect: (view: SidebarView) => void;
}) {
	onMount(() => {
		const onKeyDown = (e: KeyboardEvent) => {
			if (!(isMac ? e.metaKey : e.ctrlKey) || !e.shiftKey || e.altKey) return;
			const tab = VIEWS.find(({ key }) => key === e.key.toUpperCase());
			if (!tab) return;
			e.preventDefault();
			props.onSelect(tab.view);
		};
		document.addEventListener("keydown", onKeyDown);
		onCleanup(() => document.removeEventListener("keydown", onKeyDown));
	});

	return (
		<nav class="sidebar-tabs" aria-label="Sidebar">
			<For each={VIEWS}>
				{({ view, label, icon, key }) => {
					const isShown = () => !props.collapsed && props.activeView === view;
					return (
						<button
							type="button"
							class="sidebar-tab"
							classList={{ active: isShown() }}
							aria-label={label}
							aria-expanded={isShown()}
							title={`${label} (${modKey}+Shift+${key})`}
							onClick={() => props.onSelect(view)}
						>
							<i class={`codicon codicon-${icon}`} />
						</button>
					);
				}}
			</For>
		</nav>
	);
}

/** The view selected by the tabs. */
export default function Sidebar(props: SidebarProps) {
	// Create search results for files with content
	const fileSearchResults = (): SearchResult[] => {
		const results: SearchResult[] = [];

		const addFileToResults = (entry: FileSystemEntry, path: string = "") => {
			const fullPath = path ? `${path}/${entry.name}` : entry.name;

			if (entry.type === "file") {
				// Load file content from localStorage for search
				const fileContent = loadFileContent(fullPath);

				results.push({
					id: entry.id,
					title: entry.name,
					subtitle: path || "Root",
					description: `File: ${fullPath}`, // Base description without content preview
					content: fileContent, // Include content for search
					path: fullPath,
					icon: entry.name.endsWith(".alt") ? "file-code" : "file",
					onClick: () => props.onFileSelect(fullPath),
				});
			}

			if (entry.children) {
				for (const child of entry.children) addFileToResults(child, fullPath);
			}
		};

		for (const entry of props.files) addFileToResults(entry);
		return results;
	};

	return (
		<div class="sidebar-content">
			<Show when={props.activeView === "explorer"}>
				<FileExplorer
					files={props.files}
					onFileSelect={props.onFileSelect}
					onNewFile={props.onNewFile}
					onNewFolder={props.onNewFolder}
					onMoveEntry={props.onMoveEntry}
					onRenameEntry={props.onRenameEntry}
					onDeleteEntry={props.onDeleteEntry}
					onCopyEntry={props.onCopyEntry}
					onFileUpload={props.onFileUpload}
					activeFile={props.activeFile}
					getFilePath={props.getFilePath}
					selectedFiles={props.selectedFiles}
					onSelectionChange={props.onSelectionChange}
					creationError={props.creationError}
					setCreationError={props.setCreationError}
					checkNameConflict={props.checkNameConflict}
					showConfirmDialog={props.showConfirmDialog}
					showDeleteConfirmDialog={props.showDeleteConfirmDialog}
					globalFileCreation={props.globalFileCreation}
					setGlobalFileCreation={props.setGlobalFileCreation}
				/>
			</Show>

			<Show when={props.activeView === "search"}>
				<SearchView
					placeholder="Search files..."
					items={fileSearchResults()}
					searchFields={["title", "subtitle", "description", "content", "path"]}
					emptyMessage="No files to search"
					noResultsMessage="No files match your search"
					showAllByDefault={false}
				/>
			</Show>

			<Show when={props.activeView === "packages"}>
				<PackageManagerView
					fileSystem={props.files}
					setFileSystem={props.setFileSystem}
				/>
			</Show>

			<Show when={props.activeView === "help"}>
				<HelpView onLoadExample={props.onLoadExample} />
			</Show>
		</div>
	);
}
