<script lang="ts">
	// One value of a bill or a payment. It reads as plain text; a click turns it into a
	// field where it stands. Enter, Tab or leaving it saves, Esc puts it back. When the page takes
	// the field away (another payment opens), what was typed is saved too, to where it was typed for.
	// A number that cannot be read says so and is not saved; a save that fails keeps the text.
	import { onDestroy, tick, type Snippet } from 'svelte';
	import { parseAmount } from '#lib/receipts/bill-lines.ts';
	import { empties } from '#lib/receipts/empties.ts';
	import { dayField, readDay, readTime } from '#lib/format.ts';
	import PickDay from './PickDay.svelte';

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
		lines = 1,
		max = undefined,
		size = 'text',
		names = undefined,
		check = undefined,
		stop = undefined,
		onheld = undefined,
		hint = '',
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
		/** More than one: a text that may run over lines and grows as you type. Ctrl+Enter or leaving saves. */
		lines?: number;
		/** The longest text. Near the end the field counts. */
		max?: number;
		/** `control`: a full-size target, for a value that stands alone. */
		size?: 'text' | 'control';
		/** Offered while you type. */
		names?: string[];
		/** True: this text needs an answer first. The field stays open and shows `stop`. */
		check?: (v: string) => boolean;
		stop?: Snippet<[string, () => void]>;
		/** The page took the field away while its question was open: this text was not saved. */
		onheld?: (v: string) => void;
		/** Under the field while you type: what the change does. */
		hint?: string;
		/** An answer of false: not saved. The field opens again with the text. */
		onsave: (v: string | number | null) => unknown;
	} = $props();

	const blank = empties();
	const raw = $derived(value === null || value === undefined ? '' : String(value));
	const shown = $derived(text ?? raw);
	let editing = $state(false);
	let draft = $state('');
	let error = $state('');
	let field = $state<HTMLInputElement | HTMLTextAreaElement>();
	let opened = ''; // the value when the field opened
	let save: typeof onsave = () => {};
	let gone = false;
	const listId = `ie-${Math.random().toString(36).slice(2, 8)}`;
	const held = $derived(editing && !!check?.(draft.trim()));
	let btn = $state<HTMLButtonElement>();

	export async function start() {
		if (editing || !editable) return;
		draft = opened = kind === 'date' ? dayField(raw) : kind === 'time' ? readTime(raw) || raw : raw;
		error = '';
		save = onsave; // the one of now: the props may be of another payment when the field closes
		editing = true;
		await tick();
		field?.focus();
		if (kind === 'text' || kind === 'number') field?.select();
	}
	/** Saves the draft. False: it cannot be saved, and the field says why. */
	function commit(): boolean {
		if (!editing) return true;
		const t = String(draft ?? '').trim();
		if (held) return false;
		// Nothing typed: a newer value that came meanwhile stays.
		if (t === raw.trim() || (t === opened.trim() && !error)) {
			editing = false;
			return true;
		}
		if (t && (kind === 'date' || kind === 'time')) {
			const v = kind === 'date' ? readDay(t) : readTime(t);
			if (!v) {
				error = kind === 'date' ? 'Type a day, like 29-12-26 or 29-Dec' : 'Type a time, like 20:15';
				return false;
			}
			error = '';
			editing = false;
			if (v !== raw.trim()) void keep(v);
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
			if (n !== parseAmount(raw)) save(n);
			return true;
		}
		editing = false;
		void keep(t);
		return true;
	}
	async function keep(t: string) {
		if ((await save(t || null)) !== false || gone || editing) return;
		draft = kind === 'date' ? dayField(t) : t;
		error = 'Not saved. The text is still here.';
		editing = true;
	}
	function drop() {
		editing = false;
		error = '';
	}
	onDestroy(() => {
		gone = true;
		if (held) onheld?.(draft.trim());
		else commit();
	});
	async function key(e: KeyboardEvent) {
		if (e.key === 'Enter' && (lines === 1 || e.ctrlKey || e.metaKey)) {
			e.preventDefault();
			e.stopPropagation();
			if (commit()) {
				await tick();
				btn?.focus();
			}
		} else if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			drop();
			await tick();
			btn?.focus();
		} else if (e.key !== 'Tab' && !e.ctrlKey && !e.metaKey) e.stopPropagation(); // letters belong to the field, not to the page
	}
	/** The field leaves with the focus; not while its question is open. */
	function left(e: FocusEvent) {
		if ((e.currentTarget as HTMLElement).contains(e.relatedTarget as Node)) return;
		commit();
	}
</script>

{#if editing}
	<span class="field {align}" class:wide class:ctl={size === 'control'} class:dated={kind === 'date'} class:bad={!!error} onfocusout={left} role="presentation">
		{#if lines > 1}
			<textarea bind:this={field} bind:value={draft} rows={lines} maxlength={max} aria-label={label} aria-invalid={!!error} oninput={() => (error = '')} onkeydown={key}></textarea>
		{:else}
		<input
			bind:this={field}
			bind:value={draft}
			type="text"
			placeholder={kind === 'date' ? 'dd-mm-yy' : kind === 'time' ? '20:15' : undefined}
			inputmode={kind === 'number' ? 'decimal' : undefined}
			aria-label={label}
			aria-invalid={!!error}
			class:num={kind === 'number'}
			style={kind === 'number' ? `--w: ${Math.max(4, draft.length + 1)}ch` : ''}
			autocomplete="off"
			maxlength={max}
			list={names?.length ? listId : undefined}
			oninput={() => (error = '')}
			onkeydown={key}
		/>
		{#if kind === 'date'}<PickDay value={readDay(draft)} label={label.toLowerCase()} onpick={(d) => { draft = dayField(d); error = ''; field?.focus(); }} />{/if}
		{#if names?.length}<datalist id={listId}>{#each names as n (n)}<option value={n}></option>{/each}</datalist>{/if}
		{/if}
		{#if max && draft.length > max * 0.9}<span class="count">{max - draft.length} left</span>{/if}
		{#if hint && !held}<span class="hint">{hint}</span>{/if}
		{#if held && stop}{@render stop(draft.trim(), drop)}{/if}
		{#if error}<span class="err" role="alert">{error}</span>{/if}
	</span>
{:else if editable && (shown || (empty && blank()))}
	<button bind:this={btn} type="button" class="val {align}" class:ctl={size === 'control'} class:none={!shown} class:num={kind === 'number'} aria-label="{label}: {shown || 'none'}. Edit" onclick={start}>{shown || empty}</button>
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
	.field.dated { display: inline-flex; align-items: center; gap: 2px; }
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
	textarea { display: block; width: 100%; min-width: 0; padding: 8px 10px; border: 1px solid var(--accent); border-radius: var(--r-sm); background: var(--surface); color: var(--fg); font: inherit; line-height: 1.45; field-sizing: content; max-height: 40dvh; resize: none; }
	.field.ctl input { min-height: 36px; margin: 0; padding: 0 10px; }
	button.val.ctl { min-height: 32px; padding: 4px 0; white-space: pre-wrap; }
	@media (pointer: coarse) { button.val.ctl { min-height: 44px; } .field.ctl input { min-height: 44px; font-size: 16px; } textarea { font-size: 16px; } }
	.hint { display: block; margin-top: 4px; font-size: 12px; font-weight: 500; color: var(--dim-2); }
	.count { display: block; margin-top: 2px; font-size: 12px; color: var(--dim-2); text-align: right; }
	input:focus-visible, textarea:focus-visible { outline: 2px solid rgb(var(--accent-rgb) / 0.35); outline-offset: 0; }
	.bad input, .bad textarea { border-color: var(--debit); }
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
