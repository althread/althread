import type { ExecutionController } from "@hooks/useExecution";
import { describeActor } from "@utils/graphBuilders";
import { createEffect, For, on, Show } from "solid-js";
import type { SourceLine, StepInfo } from "../../types/vm-state";
import "./InteractiveChoices.css";

interface InteractiveChoicesProps {
	exec: ExecutionController;
	/** Highlight the lines that a choice executes. */
	onPreviewLines: (lines: SourceLine[] | null) => void;
}

/** Picks the process that executes the next step. */
export default function InteractiveChoices(props: InteractiveChoicesProps) {
	const exec = props.exec;
	let container: HTMLElement | undefined;

	const choices = () => exec.stepStatus()?.choices ?? [];
	const count = () => exec.steps().length;
	/** True if an earlier step is displayed: its choices are not known. */
	const isLookingBack = () => exec.cursor() < count();

	const execute = (choice: number) => {
		props.onPreviewLines(null);
		exec.executeStep(choice);
	};
	const undo = () => {
		props.onPreviewLines(null);
		exec.rewindSteps(count() - 1);
	};

	// Keyboard shortcuts: 1-9 pick a choice, Backspace / u undoes the last step.
	const onKeyDown = (e: KeyboardEvent) => {
		if (e.ctrlKey || e.metaKey || e.altKey || isLookingBack()) return;
		const choice = Number.parseInt(e.key, 10);
		if (choice >= 1 && choice <= choices().length) {
			e.preventDefault();
			execute(choice - 1);
		} else if ((e.key === "Backspace" || e.key === "u") && count() > 0) {
			e.preventDefault();
			undo();
		}
	};

	// Keep the number keys working: the button that had the focus disappears
	// when the list of choices changes.
	createEffect(
		on([exec.stepStatus, isLookingBack], () => {
			const { activeElement } = document;
			if (!activeElement || activeElement === document.body)
				container?.focus({ preventScroll: true });
		}),
	);

	const ChoiceCode = (choice: { step: StepInfo }) => (
		<span class="choice-code">
			<Show
				when={choice.step.kind === "run" && choice.step.lines.length > 0}
				fallback={<code>{choice.step.instructions.join("; ")}</code>}
			>
				<For each={choice.step.lines}>
					{(line) => <code>{exec.sourceText(line)}</code>}
				</For>
			</Show>
		</span>
	);

	return (
		<section
			class="interactive-choices"
			aria-label="Next step"
			ref={container}
			tabIndex={-1}
			onKeyDown={onKeyDown}
		>
			<div class="interactive-toolbar">
				<button
					type="button"
					class="icon-button"
					onClick={undo}
					disabled={count() === 0}
					title="Undo the last step (Backspace)"
				>
					<i class="codicon codicon-discard" />
					<span>Undo</span>
				</button>
				<button
					type="button"
					class="icon-button"
					onClick={() => exec.startSteps()}
					title="Restart from the initial state, with the current code"
				>
					<i class="codicon codicon-debug-restart" />
					<span>Restart</span>
				</button>
			</div>

			<Show
				when={!isLookingBack()}
				fallback={
					<div class="results-empty">
						<i class="codicon codicon-history" />
						<h4>You are looking at an earlier step</h4>
						<p>
							Go back to the last step to continue the execution, or make other
							choices from this one.
						</p>
						<div class="interactive-toolbar">
							<button
								type="button"
								class="icon-button"
								onClick={() => exec.selectStep(count())}
							>
								Go to the last step
							</button>
							<button
								type="button"
								class="icon-button"
								onClick={() => exec.rewindSteps(exec.cursor())}
							>
								Continue from step {exec.cursor()}
							</button>
						</div>
					</div>
				}
			>
				<Show
					when={choices().length > 0}
					fallback={
						<p class="interactive-hint">
							No process can execute anything. Undo steps to make other choices.
						</p>
					}
				>
					<p class="interactive-hint">
						Pick what happens next, with a click or its number. Hover a choice
						to see its code in the editor.
					</p>
					<ol class="choice-list">
						<For each={choices()}>
							{(choice, index) => (
								<li>
									<button
										type="button"
										class="choice-item"
										onClick={() => execute(index())}
										onMouseEnter={() => props.onPreviewLines(choice.lines)}
										onMouseLeave={() => props.onPreviewLines(null)}
										onFocus={() => props.onPreviewLines(choice.lines)}
										onBlur={() => props.onPreviewLines(null)}
									>
										<span class="choice-key">
											{index() < 9 ? index() + 1 : ""}
										</span>
										<span class="choice-process">{describeActor(choice)}</span>
										<ChoiceCode step={choice} />
										<i class="codicon codicon-debug-step-over choice-go" />
									</button>
								</li>
							)}
						</For>
					</ol>
				</Show>
			</Show>
		</section>
	);
}
