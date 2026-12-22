import type { Network } from "vis-network";

/**
 * Pans the view (keeping the zoom level) so that the node is visible.
 * Does nothing when the node is already comfortably inside the viewport.
 */
export function revealNode(
	network: Network,
	container: HTMLElement | undefined,
	nodeId: string | number,
) {
	if (!container) return;
	const position = network.getPosition(nodeId);
	if (!position) return;
	const dom = network.canvasToDOM(position);
	const margin = 40;
	const inside =
		dom.x >= margin &&
		dom.y >= margin &&
		dom.x <= container.clientWidth - margin &&
		dom.y <= container.clientHeight - margin;
	if (inside) return;
	network.moveTo({
		position,
		animation: { duration: 300, easingFunction: "easeInOutQuad" },
	});
}

/** Save the graph, as it is drawn in `container`, in a PNG file. */
export function downloadImage(container: HTMLElement | undefined) {
	const canvas = container?.querySelector("canvas");
	if (!canvas) return;
	const link = document.createElement("a");
	link.href = canvas.toDataURL("image/png");
	link.download = "graph.png";
	link.click();
}
