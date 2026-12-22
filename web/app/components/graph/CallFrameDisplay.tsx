import { For, Show } from "solid-js";
import type { CallFrame } from "../../types/vm-state";
import VariableDisplay from "./VariableDisplay";
import "./CallFrameDisplay.css";

interface CallFrameDisplayProps {
	program: string;
	/** The function calls that are active, innermost first, then the program. */
	frames: CallFrame[];
}

export default function CallFrameDisplay(props: CallFrameDisplayProps) {
	const isInFunction = () => props.frames.length > 1;

	return (
		<div class="call-frame-display">
			<For each={props.frames}>
				{(frame, index) => (
					<div
						class="frame-card"
						classList={{ "top-frame": isInFunction() && index() === 0 }}
					>
						<Show when={isInFunction()}>
							<div class="frame-header">
								<span class="frame-title">
									{frame.function ? `${frame.function}()` : props.program}
								</span>
								<div class="frame-meta">
									<Show when={frame.location}>
										{(location) => (
											<span class="frame-location" title="Source line">
												<i class="codicon codicon-file-code"></i>
												Line {location().line}
											</span>
										)}
									</Show>
									<span class="frame-ip" title="Instruction pointer">
										IP: {frame.instruction_pointer}
									</span>
								</div>
							</div>
						</Show>
						<div class="frame-body">
							<Show
								when={
									Object.keys(frame.variables).length > 0 ||
									frame.memory.length > 0
								}
								fallback={
									<div class="no-variables">No local variables in scope</div>
								}
							>
								<VariableDisplay
									variables={frame.variables}
									fallbackMemory={frame.memory}
								/>
							</Show>
						</div>
					</div>
				)}
			</For>
		</div>
	);
}
