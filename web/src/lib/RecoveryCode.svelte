<script lang="ts">
	// Shows a recovery code once and asks for groups 2 and 7 back.
	let { code, done }: { code: string; done: () => void } = $props();
	let typed = $state('');
	let error = $state('');
	const groups = $derived(code.split('-'));

	function confirm(e: SubmitEvent) {
		e.preventDefault();
		const parts = typed.toUpperCase().trim().split(/[\s-]+/);
		if (parts.length === 2 && parts[0] === groups[1] && parts[1] === groups[6]) done();
		else error = 'That does not match. Look at the code again.';
	}
</script>

<div class="stack">
	<h2>Your recovery code</h2>
	<p>
		Write it down or save it in a password manager. It is shown only now. If you lose your
		password <strong>and</strong> this code, the data in your vault is lost. Nobody can recover
		it, not even the admin.
	</p>
	<div class="code-box">{code}</div>
	<form class="stack" onsubmit={confirm}>
		<label>
			To confirm you saved it, type groups 2 and 7 (for example ABCD WXYZ)
			<input bind:value={typed} autocomplete="off" autocapitalize="characters" spellcheck="false" />
		</label>
		{#if error}<div class="error" role="alert">{error}</div>{/if}
		<button class="primary" type="submit">I saved it</button>
	</form>
</div>
