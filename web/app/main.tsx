import { render } from "solid-js/web";
// The fonts are part of the build: the editor works without other servers.
import "@fontsource/inter/latin-400.css";
import "@fontsource/inter/latin-500.css";
import "@fontsource/inter/latin-600.css";
import "@fontsource/inter/latin-700.css";
import "@fontsource/jetbrains-mono/latin-400.css";
import "@fontsource/jetbrains-mono/latin-400-italic.css";
import "@fontsource/jetbrains-mono/latin-500.css";
import "@fontsource/jetbrains-mono/latin-600.css";
import "@fontsource/jetbrains-mono/latin-700.css";
import "@vscode/codicons/dist/codicon.css";
import "./main.css";
import { HashRouter, Route, useNavigate } from "@solidjs/router";
import { lazy, onMount } from "solid-js";
import App from "./App";

const Tutorial = lazy(() => import("./components/tutorial/Tutorial"));

// This component will handle the redirection for any unmatched route.
const NotFound = () => {
	const navigate = useNavigate();
	onMount(() => {
		navigate("/", { replace: true });
	});
	return null; // It renders nothing, just performs the redirect.
};

const app = document.getElementById("app");

if (app) {
	render(
		() => (
			<HashRouter>
				<Route path="/tutorials" component={Tutorial} />
				<Route path="/tutorials/:stepName" component={Tutorial} />
				{/* Main app route */}
				<Route path="/" component={App} />
				{/* Wildcard route must be last. It catches any path that wasn't matched above. */}
				<Route path="*all" component={NotFound} />
			</HashRouter>
		),
		app,
	);
}
