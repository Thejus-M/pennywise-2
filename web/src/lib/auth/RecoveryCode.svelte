<script lang="ts">
	// The recovery code, shown once. It is the only way back to a vault when the password is forgotten,
	// so this screen does not go away with one tap: the last group has to be typed, or the user says
	// "later" in words. Copy and a file make it easy to keep.
	import { onMount } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import { codeText, groupsOf, sameGroup } from './recovery.ts';

	let { code, username, renewed = false, ondone }: { code: string; username: string; renewed?: boolean; ondone: () => void } = $props();
	const groups = $derived(groupsOf(code));
	let typed = $state('');
	let said = $state('');
	let sure = $state(false);
	let box = $state<HTMLElement>();
	const right = $derived(sameGroup(typed, groups.at(-1) ?? ''));

	onMount(() => {
		// A reload loses the code for good: ask first.
		const stay = (e: BeforeUnloadEvent) => e.preventDefault();
		window.addEventListener('beforeunload', stay);
		return () => window.removeEventListener('beforeunload', stay);
	});
	async function copy() {
		try {
			await navigator.clipboard.writeText(groups.join('-'));
			said = 'Copied. Paste it in a safe place now.';
		} catch {
			// Plain http has no clipboard: mark the text, the user copies it.
			const r = document.createRange();
			r.selectNodeContents(box!);
			getSelection()?.removeAllRanges();
			getSelection()?.addRange(r);
			said = 'The code is marked. Press Ctrl+C, or hold it and tap Copy.';
		}
	}
	function save() {
		const a = document.createElement('a');
		a.href = URL.createObjectURL(new Blob([codeText(groups, username, new Date())], { type: 'text/plain' }));
		a.download = 'pennywise-recovery-code.txt';
		a.click();
		setTimeout(() => URL.revokeObjectURL(a.href), 1000);
		said = 'Saved. Do not keep it beside your password.';
	}
</script>

<h2>Your recovery code</h2>
{#if renewed}<p class="new">Your old recovery code does not work any more. This is the new one.</p>{/if}
<p>If you forget the password, this is the only way back to your payments. Nobody else can open them, also not the admin.</p>
<div class="code" bind:this={box}>{#each groups as g, i (i)}<span>{g}</span>{' '}{/each}</div>
<div class="two"><Button onclick={copy}>Copy</Button><Button onclick={save}>Save as a file</Button></div>
<p class="said" role="status">{said}</p>
<form onsubmit={(e) => { e.preventDefault(); if (right) ondone(); }}>
	<label>
		<span>Type the last group, to check that you have it</span>
		<input bind:value={typed} autocomplete="off" autocapitalize="characters" spellcheck="false" />
	</label>
	<Button kind="main" type="submit" disabled={!right}>Continue</Button>
</form>
{#if sure}
	<p class="new">Without this code, a forgotten password means that your payments are lost. It does not show again.</p>
	<div class="two"><Button kind="quiet" onclick={() => (sure = false)}>Back to the code</Button><Button kind="danger" onclick={ondone}>Go on without it</Button></div>
{:else}
	<Button kind="quiet" onclick={() => (sure = true)}>I will not keep it</Button>
{/if}

<style>
	h2 { margin: 0; font-size: 18px; }
	p { margin: 0; font-size: 14px; line-height: 1.45; color: var(--dim-1); }
	.new { color: var(--pending); }
	.code {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(76px, 1fr));
		gap: 8px 10px;
		padding: 16px 12px;
		border-radius: var(--r-md);
		background: var(--surface);
		border: 1px solid var(--border-normal);
		color: var(--fg);
		font-family: var(--mono);
		font-size: 19px;
		text-align: center;
		white-space: nowrap;
		user-select: text;
	}
	.two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.said { min-height: 20px; font-size: 13px; }
	form { display: grid; gap: 12px; }
	label { display: grid; gap: 6px; font-size: 13px; font-weight: 600; color: var(--dim-1); }
	input { height: 44px; padding: 0 12px; border-radius: var(--r-md); border: 1px solid var(--border-normal); background: var(--surface); color: var(--fg); font: 600 16px var(--mono); text-transform: uppercase; }
	input:focus { outline: 2px solid var(--focus); border-color: transparent; }
</style>
