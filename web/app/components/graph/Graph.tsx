import { useGraphMaximizeHotkeys } from "@hooks/useGraphMaximizeHotkeys";
import type {
	GraphNodeKind,
	StateGraph,
	StateGraphEdge,
} from "@utils/graphBuilders";
import {
	createEffect,
	createMemo,
	createSignal,
	For,
	on,
	onCleanup,
	onMount,
	Show,
} from "solid-js";
import vis from "vis-network/dist/vis-network.esm";
import { exportStatesToCSV } from "./exportToCSV";
import GraphToolbar from "./GraphToolbar";
import { downloadImage, revealNode } from "./visHelpers";
import {
	edgeStyle,
	type GraphTheme,
	NODE_KIND_LABELS,
	networkOptions,
	nodeStyle,
	palettes,
} from "./visOptions";

interface GraphProps {
	graph: StateGraph;
	/** Number of states of the complete graph. */
	stateCount: number;
	theme: GraphTheme;
	selected: number | null;
	onSelect: (state: number) => void;
	/** Show the hidden successors of a state. */
	onExpand: (state: number) => void;
	/** Called with the selected transition, or null. */
	onEdgeSelect: (edge: StateGraphEdge | null) => void;
}

/** Below this zoom level nodes are too small to be clicked comfortably. */
const MIN_INITIAL_SCALE = 0.9;
/** Distance between two dots of the background grid, in graph units. */
const GRID_SPACING = 20;
/** Smallest on-screen distance between two dots, in pixels. */
const MIN_GRID_SPACING = 10;

/** The states of a program and the transitions between them. */
export default function Graph(props: GraphProps) {
	let container!: HTMLDivElement;
	let network: vis.Network | null = null;
	const [selectedEdge, setSelectedEdge] = createSignal<StateGraphEdge | null>(
		null,
	);
	const [maximized, setMaximized] = createSignal(false);
	useGraphMaximizeHotkeys(setMaximized);

	const nodeData = () =>
		props.graph.nodes.map(({ id, level, title, kind, hidden }) => ({
			id,
			level,
			title,
			label: "",
			...nodeStyle(kind, hidden, props.theme),
		}));

	const edgeData = () => {
		const levels = new Map(
			props.graph.nodes.map((node) => [node.id, node.level]),
		);
		return props.graph.edges.map(({ id, from, to, onCounterexample }) => ({
			id,
			from,
			to,
			...edgeStyle(onCounterexample, props.theme),
			// Edges going back to an earlier (or the same) level are drawn as arcs,
			// so that cycles do not overlap the forward edges.
			...((levels.get(to) ?? 0) <= (levels.get(from) ?? 0) && {
				smooth: { enabled: true, type: "curvedCW", roundness: 0.35 },
			}),
		}));
	};

	const pickEdge = (edge: StateGraphEdge | null) => {
		setSelectedEdge(edge);
		props.onEdgeSelect(edge);
	};

	const selectNode = (net: vis.Network) => {
		const state = props.selected;
		// A state that was just requested is not displayed yet.
		if (state === null || !props.graph.nodes.some((node) => node.id === state))
			net.unselectAll();
		else net.selectNodes([state]);
	};

	/**
	 * Show the whole graph, but not smaller than a readable size: then, start on
	 * the selected state.
	 */
	const fit = (net: vis.Network) => {
		net.fit({ animation: false });
		if (net.getScale() >= MIN_INITIAL_SCALE) return;
		const anchor = props.selected ?? props.graph.nodes[0]?.id;
		const position = anchor === undefined ? null : net.getPosition(anchor);
		if (position) net.moveTo({ position, scale: MIN_INITIAL_SCALE });
	};

	onMount(() => {
		const net: vis.Network = new vis.Network(
			container,
			{ nodes: [], edges: [] },
			networkOptions as any,
		);
		network = net;

		// vis-network runs this handler while it processes the pointer-up event.
		// An exception here would leave its gesture recognizer believing the
		// button is still pressed: the graph would then follow the mouse.
		net.on("click", ({ nodes, edges }) => {
			try {
				if (nodes?.length > 0) {
					pickEdge(null);
					props.onSelect(Number(nodes[0]));
				} else if (edges?.length > 0) {
					pickEdge(
						props.graph.edges.find((edge) => edge.id === edges[0]) ?? null,
					);
				} else {
					pickEdge(null);
				}
				// Keep the inspected state selected, whatever was clicked.
				if (!nodes?.length) selectNode(net);
				if (selectedEdge()) net.selectEdges([selectedEdge()?.id ?? ""]);
			} catch (error) {
				console.error("Graph click handler failed:", error);
			}
		});
		net.on("doubleClick", ({ nodes }) => {
			if (nodes?.length > 0) props.onExpand(Number(nodes[0]));
		});

		// Keep the background dot grid attached to the graph while panning/zooming.
		net.on("afterDrawing", () => {
			let spacing = GRID_SPACING * net.getScale();
			// Too dense once zoomed out: skip dots (multiples keep the alignment).
			while (spacing < MIN_GRID_SPACING) spacing *= 2;
			const origin = net.canvasToDOM({ x: 0, y: 0 });
			container.style.backgroundSize = `${spacing}px ${spacing}px`;
			container.style.backgroundPosition = `${origin.x}px ${origin.y}px`;
		});

		onCleanup(() => {
			net.destroy();
			network = null;
		});
	});

	createEffect(
		on(
			() => [props.graph, props.theme] as const,
			([graph], previous) => {
				if (!network) return;
				setSelectedEdge(null);
				// When states are added, keep the zoom and the place of the selection.
				const isUpdate =
					previous !== undefined &&
					previous[0].nodes.length > 0 &&
					previous[0].nodes[0]?.node === graph.nodes[0]?.node;
				const anchor = props.selected;
				const place = (net: vis.Network) =>
					anchor === null || !isUpdate
						? null
						: (net.getPositions([anchor])[anchor] ?? null);
				const scale = network.getScale();
				const center = network.getViewPosition();
				const before = place(network);

				network.setData({
					nodes: nodeData(),
					edges: edgeData(),
				} as any);
				selectNode(network);
				if (!isUpdate) {
					fit(network);
					return;
				}
				const after = place(network);
				network.moveTo({
					scale,
					position:
						before && after
							? {
									x: center.x + after.x - before.x,
									y: center.y + after.y - before.y,
								}
							: center,
				});
			},
		),
	);

	createEffect(
		on(
			() => props.selected,
			(selected) => {
				if (!network || selected === null) return;
				setSelectedEdge(null);
				selectNode(network);
				if (props.graph.nodes.some((node) => node.id === selected))
					revealNode(network, container, selected);
			},
			{ defer: true },
		),
	);

	const kinds = createMemo(() => {
		const present = new Set(props.graph.nodes.map((node) => node.kind));
		return (Object.keys(NODE_KIND_LABELS) as GraphNodeKind[]).filter((kind) =>
			present.has(kind),
		);
	});
	const selectedNode = createMemo(() =>
		props.graph.nodes.find((node) => node.id === props.selected),
	);
	const hasHidden = createMemo(() =>
		props.graph.nodes.some((node) => node.hidden > 0),
	);

	return (
		<div class="state-graph" classList={{ maximized: maximized() }}>
			<div ref={container} class="graph-canvas" />

			<div class="graph-legend">
				<For each={kinds()}>
					{(kind) => (
						<span class="graph-legend-item">
							<span
								class="graph-legend-dot"
								style={{
									background: palettes[props.theme].nodes[kind].background,
									"border-color": palettes[props.theme].nodes[kind].border,
								}}
							/>
							{NODE_KIND_LABELS[kind]}
						</span>
					)}
				</For>
				<Show when={hasHidden()}>
					<span class="graph-legend-item">
						<span class="graph-legend-dot dashed" />
						Has hidden successors
					</span>
				</Show>
			</div>

			<div class="graph-overlay">
				<Show when={selectedEdge()}>
					{(edge) => (
						<div class="graph-chip" role="status">
							<i class="codicon codicon-arrow-right" />
							<span class="graph-chip-label">{edge().label}</span>
							<Show when={edge().lines.length > 0}>
								<span class="graph-chip-detail">
									{edge().lines.length === 1 ? "line" : "lines"}{" "}
									{edge()
										.lines.map((line) => line.line)
										.join(", ")}
								</span>
							</Show>
						</div>
					)}
				</Show>
				<Show when={props.graph.nodes.length < props.stateCount}>
					<div class="graph-chip">
						<span class="graph-chip-detail">
							{props.graph.nodes.length} of {props.stateCount.toLocaleString()}{" "}
							states shown
						</span>
						<Show when={selectedNode()?.hidden}>
							{(hidden) => (
								<button
									type="button"
									class="graph-chip-action"
									onClick={() => props.onExpand(selectedNode()?.id ?? 0)}
								>
									Show {hidden()} more successor{hidden() > 1 ? "s" : ""}
								</button>
							)}
						</Show>
					</div>
				</Show>
			</div>

			<GraphToolbar
				onFullscreen={() => setMaximized((value) => !value)}
				onRecenter={() => network?.fit()}
				onDownload={() => downloadImage(container)}
				onDownloadCSV={() => exportStatesToCSV(props.graph)}
				isFullscreen={maximized()}
			/>
		</div>
	);
}
