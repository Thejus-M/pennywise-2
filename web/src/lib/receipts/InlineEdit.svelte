<script lang="ts">
	// One value on the bill. It reads as plain text; a click turns it into a
	// field where it stands. Enter, Tab or leaving it saves, Esc puts it back.
	// A number that cannot be read says so and is not saved.
	import { tick } from 'svelte';
	import { parseAmount } from './bill-lines.ts';

	let {
		value,
		text,
		label,
		kind = 'text',
		editable = true,
		empty = '',
		allowEmpty = false,
		signed = false,
		align = 'left',
		wide = false,
		onsave
	}: {
		/** What the field holds when it opens. */
		value: string | number | null | undefined;
		/** What shows while it is not being edited. */
		text?: string;
		/** The name of the value: "Quantity of Dal". */
		label: string;
		kind?: 'text' | 'number' | 'date' | 'time';
		editable?: boolean;
		/** Shown, faint, when there is no value: "Add time". */
		empty?: string;
		allowEmpty?: boolean;
		signed?: boolean;
		align?: 'left' | 'right' | 'center';
		wide?: boolean;
		onsave: (v: string | number | null) => void;
	} = $props();

	const raw = $derived(value === null || value === undefined ? '' : String(value));
	const shown = $derived(text ?? raw);
	let editing = $state(false);
	let draft = $state('');
	let error = $state('');
	let field = $state<HTMLInputElement>();
	let btn = $state<HTMLButtonElement>();

	async function start() {
		draft = raw;
		error = '';
		editing = true;
		await tick();
		field?.focus();
		if (kind === 'text' || kind === 'number') field?.select();
	}
	/** Saves the draft. False: it cannot be saved, and the field says why. */
	function commit(): boolean {
		if (!editing) return true;
		const t = String(draft ?? '').trim();
		if (t === raw.trim()) {
			editing = false;
			return true;
		}
		if (!t && !allowEmpty) {
			// Cleared a value the bill needs: keep the old one.
			editing = false;
			return true;
		}
		if (kind === 'number' && t) {
			const n = parseAmount(t);
			if (n === null) error = 'Type a number, like 120 or 1,250.50';
			else if (n < 0 && !signed) error = 'This cannot be below 0';
			if (error && (n === null || (n < 0 && !signed))) return false;
			error = '';
			editing = false;
			if (n !== parseAmount(raw)) onsave(n);
			return true;
		}
		editing = false;
		onsave(t || null);
		return true;
	}
	async function key(e: KeyboardEvent) {
		if (e.key === 'Enter') {
			e.preventDefault();
			e.stopPropagation();
			if (commit()) {
				await tick();
				btn?.focus();
			}
		} else if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			editing = false;
			await tick();
			btn?.focus();
		}
	}
</script>

{#if editing}
	<span class="field {align}" class:wide class:bad={!!error}>
		<input
			bind:this={field}
			bind:value={draft}
			type={kind === 'date' || kind === 'time' ? kind : 'text'}
			inputmode={kind === 'number' ? 'decimal' : undefined}
			aria-label={label}
			aria-invalid={!!error}
			class:num={kind === 'number'}
			style={kind === 'number' ? `--w: ${Math.max(4, draft.length + 1)}ch` : ''}
			autocomplete="off"
			oninput={() => (error = '')}
			onkeydown={key}
			onblur={commit}
		/>
		{#if error}<span class="err" role="alert">{error}</span>{/if}
	</span>
{:else if editable && (shown || empty)}
	<button bind:this={btn} type="button" class="val {align}" class:none={!shown} class:num={kind === 'number'} aria-label="{label}: {shown || 'none'}. Edit" onclick={start}>{shown || empty}</button>
{:else if shown}
	<span class="val still {align}" class:num={kind === 'number'}>{shown}</span>
{/if}

<style>
	.val {
		font: inherit;
		font-size: inherit;
		letter-spacing: inherit;
		text-transform: inherit;
		color: inherit;
		min-width: 0;
		max-width: 100%;
		overflow-wrap: anywhere;
		border-radius: var(--r-xs);
		text-align: left;
	}
	.val.num { font-family: var(--mono); }
	button.val {
		position: relative;
		cursor: text;
		text-decoration: underline dotted transparent;
		text-decoration-thickness: 1px;
		text-underline-offset: 4px;
		transition: background-color var(--t-fast) var(--ease-out), text-decoration-color var(--t-fast) var(--ease-out);
	}
	/* The whole cell takes the tap, not only the letters. */
	button.val::after { content: ''; position: absolute; inset: -5px -4px; }
	@media (pointer: coarse) {
		button.val { text-decoration-color: rgb(var(--fg-rgb) / 0.28); }
		button.val::after { inset: -9px -5px; }
	}
	@media (hover: hover) {
		button.val:hover { background: var(--fill-hover); box-shadow: 0 0 0 3px var(--fill-hover); text-decoration-color: var(--accent); }
	}
	.val.none { color: var(--dim-4); font-weight: 500; }
	.right { text-align: right; }
	.center { text-align: center; }
	.field { position: relative; display: inline-block; min-width: 0; max-width: 100%; }
	.field.wide { display: block; width: 100%; }
	input {
		width: 100%;
		min-width: 0;
		margin: -4px 0;
		padding: 3px 6px;
		border: 1px solid var(--accent);
		border-radius: var(--r-sm);
		background: var(--surface);
		color: var(--fg);
		font: inherit;
		letter-spacing: inherit;
		text-align: inherit;
	}
	input.num { font-family: var(--mono); width: var(--w); max-width: 100%; min-width: 4.5em; }
	.right input.num { float: right; }
	input:focus-visible { outline: 2px solid rgb(var(--accent-rgb) / 0.35); outline-offset: 0; }
	.bad input { border-color: var(--debit); }
	.err {
		position: absolute;
		z-index: 7;
		top: calc(100% + 6px);
		left: 0;
		width: max-content;
		max-width: 220px;
		padding: 5px 9px;
		border-radius: var(--r-sm);
		background: var(--debit-container);
		color: var(--debit);
		font-family: var(--sans);
		font-size: 12px;
		font-weight: 600;
		text-align: left;
		text-transform: none;
		letter-spacing: 0;
	}
	.right .err { left: auto; right: 0; }
</style>
