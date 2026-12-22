import { createEffect, createSignal, onCleanup, Show } from "solid-js";
import "./GraphToolbar.css";

interface GraphToolbarProps {
	onFullscreen: () => void;
	onRecenter: () => void;
	onDownload: () => void;
	onDownloadCSV: () => void;
	isFullscreen: boolean;
}

export default function GraphToolbar(props: GraphToolbarProps) {
	const [showDownloadMenu, setShowDownloadMenu] = createSignal(false);

	// Close the menu when clicking anywhere, or with Escape.
	createEffect(() => {
		if (!showDownloadMenu()) return;
		const close = () => setShowDownloadMenu(false);
		const closeOnEscape = (e: KeyboardEvent) => {
			if (e.key === "Escape") close();
		};
		document.addEventListener("click", close);
		document.addEventListener("keydown", closeOnEscape);
		onCleanup(() => {
			document.removeEventListener("click", close);
			document.removeEventListener("keydown", closeOnEscape);
		});
	});

	const fullscreenLabel = () =>
		props.isFullscreen ? "Exit full screen (Esc, F)" : "Full screen (F)";

	return (
		<div class="graph-toolbar" role="toolbar" aria-label="Graph">
			<button
				type="button"
				title={fullscreenLabel()}
				aria-label={fullscreenLabel()}
				onClick={() => props.onFullscreen()}
			>
				<i
					class={`codicon codicon-${props.isFullscreen ? "chrome-close" : "screen-full"}`}
				/>
			</button>
			<button
				type="button"
				title="Fit the graph to the view"
				aria-label="Fit the graph to the view"
				onClick={() => props.onRecenter()}
			>
				<i class="codicon codicon-record" />
			</button>

			<div class="download-dropdown">
				<button
					type="button"
					title="Download"
					aria-label="Download"
					aria-haspopup="menu"
					aria-expanded={showDownloadMenu()}
					onClick={(e) => {
						e.stopPropagation();
						setShowDownloadMenu(!showDownloadMenu());
					}}
				>
					<i class="codicon codicon-desktop-download" />
				</button>

				<Show when={showDownloadMenu()}>
					<div class="download-menu" role="menu">
						<button
							type="button"
							role="menuitem"
							class="download-menu-item"
							onClick={() => props.onDownload()}
						>
							<i class="codicon codicon-file-media" />
							Download as PNG
						</button>
						<button
							type="button"
							role="menuitem"
							class="download-menu-item"
							onClick={() => props.onDownloadCSV()}
						>
							<i class="codicon codicon-file-text" />
							Download as CSV
						</button>
					</div>
				</Show>
			</div>
		</div>
	);
}
