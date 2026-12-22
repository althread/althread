import type { FileSystemEntry } from "@components/fileexplorer/FileExplorer";
import {
	findEntryAndParent,
	findTargetDirectory,
} from "@utils/fileSystemUtils";
import {
	getDefaultContentForFile,
	STORAGE_KEYS,
	saveFileContent,
} from "@utils/storage";

const contentKey = (path: string) => STORAGE_KEYS.FILE_CONTENT_PREFIX + path;

const joinPath = (directory: string, name: string) =>
	directory === "" ? name : `${directory}/${name}`;

/** Call `visit` with the path of each file of the entry, relative to it. */
const forEachFile = (
	entry: FileSystemEntry,
	visit: (relativePath: string) => void,
	relativePath = "",
) => {
	if (entry.type === "file") visit(relativePath);
	for (const child of entry.children ?? [])
		forEachFile(child, visit, `${relativePath}/${child.name}`);
};

/** Copy the content of the files of an entry to another path. */
const copyContent = (
	entry: FileSystemEntry,
	from: string,
	to: string,
	keepOriginal: boolean,
) =>
	forEachFile(entry, (path) => {
		const content = localStorage.getItem(contentKey(from + path));
		if (content === null) return;
		if (!keepOriginal) localStorage.removeItem(contentKey(from + path));
		saveFileContent(to + path, content);
	});

const removeContent = (entry: FileSystemEntry, from: string) =>
	forEachFile(entry, (path) =>
		localStorage.removeItem(contentKey(from + path)),
	);

/** Copy an entry and give new identifiers to the copies. */
const duplicateEntry = (
	entry: FileSystemEntry,
	name: string,
): FileSystemEntry => ({
	id: crypto.randomUUID(),
	name,
	type: entry.type,
	children: entry.children?.map((child) => duplicateEntry(child, child.name)),
});

export const createFileOperationsHandlers = (
	fileSystem: () => FileSystemEntry[],
	setFileSystem: (fs: FileSystemEntry[]) => void,
	setCreationError: (error: string | null) => void,
	openFile: (file: FileSystemEntry) => void,
	selectedFiles: () => string[],
	setSelectedFiles: (files: string[]) => void,
) => {
	/** The entries are modified in a copy, that then replaces the file system. */
	const editableCopy = (): FileSystemEntry[] => structuredClone(fileSystem());

	const createEntry = (
		entry: FileSystemEntry,
		directory: string,
		content?: string,
	): boolean => {
		const next = editableCopy();
		const target = findTargetDirectory(next, directory);
		if (!target) {
			setCreationError("Target directory not found.");
			return false;
		}
		if (target.some((existing) => existing.name === entry.name)) {
			setCreationError("A file or folder with this name already exists.");
			return false;
		}
		setCreationError(null);
		target.push(entry);
		if (content !== undefined)
			saveFileContent(joinPath(directory, entry.name), content);
		setFileSystem(next);
		return true;
	};

	/** Create a file and open it. */
	const handleNewFile = (
		name: string,
		directory = "",
		content = getDefaultContentForFile(name),
	) => {
		const file: FileSystemEntry = {
			id: crypto.randomUUID(),
			name,
			type: "file",
		};
		if (createEntry(file, directory, content)) openFile(file);
	};

	const handleNewFolder = (name: string, directory = "") => {
		createEntry(
			{ id: crypto.randomUUID(), name, type: "directory", children: [] },
			directory,
		);
	};

	/** Move an entry to a directory, where it can replace an existing entry. */
	const moveEntry = (source: string, directory: string, replaced?: string) => {
		if (source === directory || directory.startsWith(`${source}/`)) {
			console.warn("An entry cannot move into itself");
			return;
		}
		const next = editableCopy();
		const found = findEntryAndParent(next, source);
		const target = findTargetDirectory(next, directory);
		if (!found || !target) {
			console.error(`Cannot move ${source} to "${directory}"`);
			return;
		}
		const { entry, parent } = found;
		const destination = joinPath(directory, entry.name);
		if (source === destination) return;
		parent.splice(parent.indexOf(entry), 1);
		if (replaced !== undefined) {
			for (const existing of target.filter((e) => e.name === replaced)) {
				removeContent(existing, joinPath(directory, replaced));
				target.splice(target.indexOf(existing), 1);
			}
		}
		target.push(entry);
		copyContent(entry, source, destination, false);
		setFileSystem(next);
	};

	const handleRenameEntry = (path: string, name: string) => {
		const next = editableCopy();
		const found = findEntryAndParent(next, path);
		if (!found || found.entry.name === name) return;
		// Conflicts are checked by the file explorer.
		found.entry.name = name;
		const directory = path.split("/").slice(0, -1).join("/");
		copyContent(found.entry, path, joinPath(directory, name), false);
		setFileSystem(next);
	};

	const handleDeleteEntry = (path: string) => {
		const next = editableCopy();
		const found = findEntryAndParent(next, path);
		if (!found) return;
		found.parent.splice(found.index, 1);
		removeContent(found.entry, path);
		setFileSystem(next);
		setSelectedFiles(selectedFiles().filter((selected) => selected !== path));
	};

	const handleCopyEntry = (source: string, directory: string, name: string) => {
		const next = editableCopy();
		const found = findEntryAndParent(next, source);
		const target = findTargetDirectory(next, directory);
		if (!found || !target) {
			console.error(`Cannot copy ${source} to "${directory}"`);
			return;
		}
		copyContent(found.entry, source, joinPath(directory, name), true);
		target.push(duplicateEntry(found.entry, name));
		setFileSystem(next);
	};

	const handleFileUpload = async (files: File[], directory: string) => {
		const contents = await Promise.all(files.map((file) => file.text()));
		const next = editableCopy();
		const target = findTargetDirectory(next, directory);
		if (!target) return;
		files.forEach((file, i) => {
			saveFileContent(joinPath(directory, file.name), contents[i]);
			// An existing file is replaced.
			if (target.some((entry) => entry.name === file.name)) return;
			target.push({ id: crypto.randomUUID(), name: file.name, type: "file" });
		});
		setFileSystem(next);
	};

	return {
		handleNewFile,
		handleNewFolder,
		handleMoveEntry: (source: string, directory: string) =>
			moveEntry(source, directory),
		handleMoveWithReplacement: moveEntry,
		handleRenameEntry,
		handleDeleteEntry,
		handleCopyEntry,
		handleFileUpload,
	};
};
