import {
	DEFAULT_MAX_STATES,
	type ExecutionController,
	LARGEST_MAX_STATES,
} from "@hooks/useExecution";
import { createSignal, createUniqueId, For, onCleanup, Show } from "solid-js";
import "./CheckOptionsMenu.css";

/** The button next to "Check", that opens the options of the model checker. */
export default function CheckOptionsMenu(props: { exec: ExecutionController }) {
	const [isOpen, setIsOpen] = createSignal(false);
	const menuId = createUniqueId();
	const options = () => props.exec.checkOptions();
	let container!: HTMLDivElement;
	let button!: HTMLButtonElement;

	const limits = () =>
		[
			...new Set([
				10_000,
				DEFAULT_MAX_STATES,
				300_000,
				LARGEST_MAX_STATES,
				options().maxStates,
			]),
		].sort((a, b) => a - b);

	const Menu = () => {
		const closeOutside = (e: PointerEvent) => {
			if (!container.contains(e.target as Node)) setIsOpen(false);
		};
		const closeOnEscape = (e: KeyboardEvent) => {
			if (e.key !== "Escape") return;
			setIsOpen(false);
			button.focus();
		};
		document.addEventListener("pointerdown", closeOutside);
		document.addEventListener("keydown", closeOnEscape);
		onCleanup(() => {
			document.removeEventListener("pointerdown", closeOutside);
			document.removeEventListener("keydown", closeOnEscape);
		});

		return (
			<fieldset id={menuId} class="check-options" aria-label="Check options">
				<label class="check-option">
					<input
						type="checkbox"
						checked={options().deadlocks}
						onChange={(e) =>
							props.exec.setCheckOptions({
								deadlocks: e.currentTarget.checked,
							})
						}
					/>
					<span>
						Report deadlocks
						<small>States where the remaining processes wait forever.</small>
					</span>
				</label>
				<label class="check-option">
					<span>
						State limit
						<small>
							The check is inconclusive if the program has more states.
						</small>
					</span>
					<select
						value={options().maxStates}
						onChange={(e) =>
							props.exec.setCheckOptions({
								maxStates: Number(e.currentTarget.value),
							})
						}
					>
						<For each={limits()}>
							{(limit) => (
								<option value={limit} selected={limit === options().maxStates}>
									{limit.toLocaleString()}
								</option>
							)}
						</For>
					</select>
				</label>
			</fieldset>
		);
	};

	return (
		<div class="check-options-anchor" ref={container}>
			<button
				type="button"
				ref={button}
				class="vscode-button check-options-button"
				classList={{ active: isOpen() }}
				title="Check options"
				aria-label="Check options"
				aria-expanded={isOpen()}
				aria-controls={menuId}
				onClick={() => setIsOpen(!isOpen())}
			>
				<i class="codicon codicon-chevron-down" />
			</button>
			<Show when={isOpen()}>
				<Menu />
			</Show>
		</div>
	);
}
