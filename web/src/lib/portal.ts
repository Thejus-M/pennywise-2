// Moves an element to <body> while `on` is true, so no page layout, scroll container or stacking context
// can hide or clip it (the phone filter sheet). Svelte's scoped classes stay on the node, so its styles apply.
export function portal(node: HTMLElement, on = true) {
	const home = node.parentNode;
	const marker = document.createComment('portal');
	function place(v: boolean) {
		if (v && node.parentNode !== document.body) {
			home?.insertBefore(marker, node);
			document.body.appendChild(node);
		} else if (!v && marker.parentNode) {
			marker.parentNode.insertBefore(node, marker);
			marker.remove();
		}
	}
	place(on);
	return {
		update: (v: boolean) => place(v),
		destroy: () => {
			marker.remove();
			if (node.parentNode === document.body) node.remove();
		}
	};
}
