import type { GraphNodeKind } from "@utils/graphBuilders";

/** Same orange as `--ifm-color-primary`. */
export const THEME_PRIMARY = "hsl(29.329, 66.552%, 52.544%)";

export type GraphTheme = "light" | "dark";

interface Swatch {
	background: string;
	border: string;
}

interface GraphPalette {
	nodes: Record<GraphNodeKind, Swatch>;
	edge: string;
	counterexampleEdge: string;
}

export const palettes: Record<GraphTheme, GraphPalette> = {
	dark: {
		nodes: {
			normal: { background: "#4a4d52", border: "#7a7f86" },
			initial: { background: "#2f5f8a", border: "#75beff" },
			final: { background: "#2e2e32", border: "#a0a0a0" },
			counterexample: { background: "#7a2f2f", border: "#f48771" },
			deadlock: { background: "#7d5a00", border: "#ffcc4d" },
		},
		edge: "#6b6b6b",
		counterexampleEdge: "#f48771",
	},
	light: {
		nodes: {
			normal: { background: "#e6dccf", border: "#a8998a" },
			initial: { background: "#cfe3f7", border: "#2a6fb0" },
			final: { background: "#fffaf2", border: "#6f6256" },
			counterexample: { background: "#f9d9d4", border: "#c4314b" },
			deadlock: { background: "#ffe08a", border: "#946200" },
		},
		edge: "#b5a796",
		counterexampleEdge: "#c4314b",
	},
};

/** The legend of the graph, in this order. */
export const NODE_KIND_LABELS: Record<GraphNodeKind, string> = {
	initial: "Initial state",
	counterexample: "Counterexample",
	deadlock: "Deadlock",
	final: "End of the program",
	normal: "Other state",
};

/** vis-network style of a node. A dashed border tells that successors are hidden. */
export function nodeStyle(
	kind: GraphNodeKind,
	hidden: number,
	theme: GraphTheme,
) {
	const swatch = palettes[theme].nodes[kind];
	return {
		color: { ...swatch, highlight: swatch, hover: swatch },
		size: kind === "normal" || kind === "final" ? 7 : 9,
		shapeProperties: { borderDashes: hidden > 0 ? [3, 3] : false },
	};
}

/** vis-network style of an edge. Labels are never drawn: the selected edge is described in a chip. */
export function edgeStyle(onCounterexample: boolean, theme: GraphTheme) {
	const color = onCounterexample
		? palettes[theme].counterexampleEdge
		: palettes[theme].edge;
	return {
		color: { color, highlight: THEME_PRIMARY, hover: THEME_PRIMARY },
		width: onCounterexample ? 2 : 1,
	};
}

/**
 * The layout is computed once (hierarchical, left to right) and physics is
 * disabled, so the graph never moves unless the user pans or zooms it.
 */
export const networkOptions = {
	autoResize: true,
	layout: {
		hierarchical: {
			enabled: true,
			direction: "LR",
			sortMethod: "directed",
			shakeTowards: "roots",
			levelSeparation: 48,
			nodeSpacing: 30,
			treeSpacing: 60,
		},
	},
	physics: { enabled: false },
	nodes: {
		shape: "dot",
		borderWidth: 2,
		borderWidthSelected: 3,
		chosen: {
			// A custom function replaces vis' default highlight: set it here.
			node: (
				values: any,
				_id: unknown,
				selected: boolean,
				hovering: boolean,
			) => {
				if (selected || hovering) values.borderColor = THEME_PRIMARY;
				if (selected) {
					values.size += 3;
					values.borderWidth = 3;
				}
			},
			label: false,
		},
	},
	edges: {
		arrows: { to: { enabled: true, scaleFactor: 0.5 } },
		smooth: {
			enabled: true,
			type: "cubicBezier",
			forceDirection: "horizontal",
		},
		selectionWidth: 1.5,
		hoverWidth: 0.5,
	},
	interaction: {
		hover: true,
		tooltipDelay: 150,
		dragNodes: false,
		multiselect: false,
		selectConnectedEdges: false,
		zoomSpeed: 0.6,
	},
};
