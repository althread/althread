import type { ExecutionController } from "@hooks/useExecution";
import { describeActor } from "@utils/graphBuilders";
import { For, Show } from "solid-js";
import "./Timeline.css";

interface TimelineProps {
	exec: ExecutionController;
	onOpenLine: (file: string, line: number) => void;
}

/** Selects the step that all the views show. */
export default function Timeline(props: TimelineProps) {
	const exec = props.exec;
	const count = () => exec.steps().length;
	const cycleStart = () => exec.checked()?.cycle_start;

	/** The counterexample ends in a state that never changes. */
	const isStuttering = () => exec.steps().at(-1)?.kind === "stutter";

	const Button = (button: {
		label: string;
		icon: string;
		target: number;
		disabled: boolean;
	}) => (
		<button
			type="button"
			class="timeline-button"
			title={button.label}
			aria-label={button.label}
			disabled={button.disabled}
			onClick={() => exec.selectStep(button.target)}
		>
			<i class={`codicon codicon-${button.icon}`} />
		</button>
	);

	return (
		<fieldset class="timeline" aria-label="Timeline of the execution">
			<div class="timeline-controls">
				<Button
					label="Initial state"
					icon="debug-reverse-continue"
					target={0}
					disabled={exec.cursor() === 0}
				/>
				<Button
					label="Previous step (←)"
					icon="chevron-left"
					target={exec.cursor() - 1}
					disabled={exec.cursor() === 0}
				/>
				<div class="timeline-track">
					<input
						type="range"
						min={0}
						max={count()}
						value={exec.cursor()}
						disabled={count() === 0}
						aria-label="Step"
						aria-valuetext={`Step ${exec.cursor()} of ${count()}`}
						onInput={(e) => exec.selectStep(e.currentTarget.valueAsNumber)}
					/>
					<Show when={cycleStart() !== undefined && !isStuttering()}>
						<div
							class="timeline-cycle"
							style={{ left: `${(100 * (cycleStart() ?? 0)) / count()}%` }}
							title="These steps repeat forever"
						/>
					</Show>
				</div>
				<Button
					label="Next step (→)"
					icon="chevron-right"
					target={exec.cursor() + 1}
					disabled={exec.cursor() === count()}
				/>
				<Button
					label="Last step"
					icon="debug-continue"
					target={count()}
					disabled={exec.cursor() === count()}
				/>
				<span class="timeline-position">
					{exec.cursor()} / {count()}
				</span>
			</div>
			<div class="timeline-step">
				<Show
					when={exec.currentStep()}
					fallback={<span class="timeline-muted">Initial state</span>}
				>
					{(step) => (
						<>
							<span class="timeline-actor">{describeActor(step())}</span>
							<For each={step().lines.slice(0, 1)}>
								{(line) => (
									<button
										type="button"
										class="timeline-code"
										title={`Open ${line.file}, line ${line.line}`}
										onClick={() => props.onOpenLine(line.file, line.line)}
									>
										{exec.sourceText(line)}
									</button>
								)}
							</For>
							<Show when={step().lines.length > 1}>
								<span class="timeline-muted">
									+{step().lines.length - 1} line
									{step().lines.length > 2 ? "s" : ""}
								</span>
							</Show>
							<Show when={step().lines.length === 0}>
								<span class="timeline-muted">{step().instructions[0]}</span>
							</Show>
						</>
					)}
				</Show>
				<Show when={cycleStart() !== undefined}>
					<span class="timeline-repeat">
						<i class="codicon codicon-sync" />
						{isStuttering()
							? "nothing changes afterwards"
							: `steps ${(cycleStart() ?? 0) + 1}–${count()} repeat forever`}
					</span>
				</Show>
			</div>
		</fieldset>
	);
}
