import type { FileSystemEntry } from "@components/fileexplorer/FileExplorer";
import { findEntryById, findFileByPath } from "@utils/fileSystemUtils";
import { loadSetting, STORAGE_KEYS, saveSetting } from "@utils/storage";
import { batch, createEffect, createMemo, createSignal } from "solid-js";

interface SavedTabs {
	/** The identifiers of the open files. */
	open: string[];
	active: string | null;
}

/**
 * The open files and the active one. They are kept by identifier, so that moving
 * or renaming a file does not affect them, and closed when they are deleted.
 */
export const createEditorManager = (fileSystem: () => FileSystemEntry[]) => {
	const saved = loadSetting<SavedTabs>(STORAGE_KEYS.OPEN_FILES, {
		open: [],
		active: null,
	});
	const [openIds, setOpenIds] = createSignal(saved.open);
	const [activeId, setActiveId] = createSignal(saved.active);

	const openFiles = createMemo(() =>
		openIds()
			.map((id) => findEntryById(fileSystem(), id))
			.filter((entry) => entry !== null),
	);
	/** The last open file replaces the active one when it is closed. */
	const activeFile = createMemo(
		() =>
			openFiles().find((file) => file.id === activeId()) ??
			openFiles().at(-1) ??
			null,
	);

	createEffect(() =>
		saveSetting(STORAGE_KEYS.OPEN_FILES, {
			open: openFiles().map((file) => file.id),
			active: activeFile()?.id ?? null,
		}),
	);

	const openFile = (file: FileSystemEntry) =>
		batch(() => {
			if (!openIds().includes(file.id)) setOpenIds([...openIds(), file.id]);
			setActiveId(file.id);
		});

	/** Open the file at `path`. Returns false if it does not exist. */
	const openPath = (path: string): boolean => {
		const file = findFileByPath(fileSystem(), path);
		if (file) openFile(file);
		return file !== null;
	};

	const closeFile = (file: FileSystemEntry) =>
		setOpenIds(openIds().filter((id) => id !== file.id));

	return { openFiles, activeFile, openFile, openPath, closeFile };
};
