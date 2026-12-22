/** Builds what the state graph displays. */

import type { GraphNode, SourceLine, StepInfo } from "../types/vm-state";

/** Role of a state in the graph, used to pick its color. */
export type GraphNodeKind =
	| "initial"
	| "deadlock"
	| "counterexample"
	| "final"
	| "normal";

export interface StateGraphNode {
	id: number;
	level: number;
	kind: GraphNodeKind;
	title: string;
	/** Number of successors that are not displayed. */
	hidden: number;
	node: GraphNode;
}

export interface StateGraphEdge {
	id: string;
	from: number;
	to: number;
	label: string;
	lines: SourceLine[];
	instructions: string[];
	onCounterexample: boolean;
}

export interface StateGraph {
	nodes: StateGraphNode[];
	edges: StateGraphEdge[];
}

/** "Worker#1", or "message to Worker#1" for a delivery. */
export const describeActor = (step: StepInfo): string => {
	switch (step.kind) {
		case "deliver":
			return `message to ${step.process}#${step.pid}`;
		case "stutter":
			return "end of the program";
		default:
			return `${step.process}#${step.pid}`;
	}
};

const nodeKind = (
	node: GraphNode,
	onCounterexample: boolean,
): GraphNodeKind => {
	if (node.deadlock) return "deadlock";
	if (node.id === 0) return "initial";
	if (onCounterexample) return "counterexample";
	return node.expanded && node.successors.length === 0 ? "final" : "normal";
};

/** @param path the states visited by the counterexample, in order. */
export function buildStateGraph(
	nodes: GraphNode[],
	path: number[],
): StateGraph {
	const displayed = new Set(nodes.map((node) => node.id));
	const statesOnPath = new Set(path);
	const edgesOnPath = new Set(path.slice(1).map((to, i) => `${path[i]}-${to}`));

	const graph: StateGraph = { nodes: [], edges: [] };
	for (const node of nodes) {
		const hidden = new Set<number>();
		node.successors.forEach((successor, i) => {
			const { to } = successor;
			if (!displayed.has(to)) {
				hidden.add(to);
				return;
			}
			graph.edges.push({
				id: `${node.id}-${to}-${i}`,
				from: node.id,
				to,
				label: describeActor(successor),
				lines: successor.lines,
				instructions: successor.instructions,
				onCounterexample: edgesOnPath.has(`${node.id}-${to}`),
			});
		});

		const onPath = statesOnPath.has(node.id);
		const details = [
			`State ${node.id}`,
			`depth ${node.level}`,
			node.id === 0 && "initial state",
			node.deadlock && "deadlock",
			onPath && "on the counterexample",
			node.expanded &&
				node.successors.length === 0 &&
				!node.deadlock &&
				"every process ended",
			!node.expanded && "not fully explored",
			hidden.size > 0 &&
				`${hidden.size} more successor${hidden.size > 1 ? "s" : ""}, double-click to show`,
		];
		graph.nodes.push({
			id: node.id,
			level: node.level,
			kind: nodeKind(node, onPath),
			title: details.filter(Boolean).join(" · "),
			hidden: hidden.size,
			node,
		});
	}
	return graph;
}
