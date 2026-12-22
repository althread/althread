/** Messages exchanged with the execution worker. */

import type {
	CheckResult,
	GraphNode,
	RunResult,
	StepSessionStart,
	StepSessionUpdate,
	StepStatus,
} from "../../pkg/althread_web";

/** A program to execute: its main file and the files it can import. */
export interface Program {
	source: string;
	filePath: string;
	files: Record<string, string>;
}

export interface CheckOptions {
	maxStates: number;
	/** Report the states where every remaining process is blocked. */
	deadlocks: boolean;
}

export interface Requests {
	run: { params: { program: Program; maxSteps: number }; result: RunResult };
	check: {
		params: { program: Program; options: CheckOptions };
		result: CheckResult;
	};
	/** Describe some states of the graph of the last check. */
	states: { params: { states: number[] }; result: GraphNode[] };
	/** Start a step-by-step execution, that `step` and `rewind` control. */
	startSteps: { params: { program: Program }; result: StepSessionStart };
	step: { params: { choice: number }; result: StepSessionUpdate };
	rewind: { params: { steps: number }; result: StepStatus };
}

export type RequestType = keyof Requests;

export interface RequestMessage<K extends RequestType = RequestType> {
	id: number;
	type: K;
	params: Requests[K]["params"];
}

export interface Progress {
	states: number;
	/** States found but not explored yet. */
	pending: number;
	depth: number;
}

export type ResponseMessage =
	| { id: number; result: unknown }
	| { id: number; progress: Progress }
	/** `crashed` tells that the worker cannot be used anymore. */
	| { id: number; error: unknown; crashed: boolean };
