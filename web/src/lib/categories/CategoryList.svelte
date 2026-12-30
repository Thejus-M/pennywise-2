<script lang="ts">
	// Every category the user can pick, with its subcategories and how many payments use each.
	// Add, rename and delete. A delete says what happens to its payments first: they move to
	// another category, or they have none. Undo in the toast brings all of it back.
	import { store } from '#lib/store.svelte.ts';
	import Segment from '#lib/ui/Segment.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	type Kind = 'expense' | 'income';
	let kind = $state<Kind>('expense');
	const cats = $derived((store.categories ?? []).filter((c: any) => (kind === 'income' ? c.type === 'income' : c.type !== 'income')));

	// Payments in each category and subcategory, by name.
	const counts = $derived.by(() => {
		const m = new Map<string, number>();
		for (const t of store.snap?.transactions ?? []) {
			if (!t.category) continue;
			m.set(t.category, (m.get(t.category) ?? 0) + 1);
			if (t.subcategory) m.set(`${t.category}\u0000${t.subcategory}`, (m.get(`${t.category}\u0000${t.subcategory}`) ?? 0) + 1);
		}
		return m;
	});
	const count = (c: string, s = '') => counts.get(s ? `${c}\u0000${s}` : c) ?? 0;
	const paymentsText = (n: number) => (n === 1 ? '1 payment' : `${n} payments`);

	// The one sheet open now.
	type Open = { do: 'add'; parent: string } | { do: 'rename'; cat: string; sub: string } | { do: 'delete'; cat: string; sub: string };
	let open = $state<Open | null>(null);
	let text = $state('');
	let moveTo = $state('');
	let busy = $state(false);

	function start(o: Open) {
		open = o;
		text = o.do === 'rename' ? o.sub || o.cat : '';
		moveTo = '';
	}
	const close = () => (open = null);

	const menu = (cat: any, sub = ''): MenuItem[] => {
		const list: MenuItem[] = [];
		if (!sub) list.push({ icon: 'plus', label: 'Add a subcategory', disabled: store.offline, run: () => start({ do: 'add', parent: cat.name }) });
		list.push({ icon: 'pencil', label: 'Rename', disabled: store.offline, run: () => start({ do: 'rename', cat: cat.name, sub }) });
		list.push({ icon: 'trash', label: 'Delete', danger: true, disabled: store.offline, run: () => start({ do: 'delete', cat: cat.name, sub }) });
		return list;
	};

	// Delete: how many payments it moves, and where they may go (not into itself).
	const doomed = $derived.by(() => {
		if (open?.do !== 'delete') return { n: 0, subs: 0 };
		if (open.sub) return { n: count(open.cat, open.sub), subs: 0 };
		const c = cats.find((x: any) => x.name === (open as any).cat);
		return { n: count(open.cat), subs: c?.subcategories?.length ?? 0 };
	});
	const targets = $derived.by(() => {
		if (open?.do !== 'delete') return [];
		const o = open;
		const out: { value: string; label: string }[] = [];
		for (const c of cats) {
			if (!o.sub && c.name === o.cat) continue;
			if (!(c.name === o.cat && o.sub)) out.push({ value: `${c.name}\u0000`, label: c.name });
			for (const s of c.subcategories ?? []) if (!(c.name === o.cat && s === o.sub)) out.push({ value: `${c.name}\u0000${s}`, label: `${c.name} › ${s}` });
		}
		return out;
	});

	async function save() {
		if (!open || busy) return;
		busy = true;
		const o = open;
		let ok = false;
		if (o.do === 'add') ok = !!text.trim() && (await store.newCategory(text.trim(), o.parent, kind === 'income'));
		else if (o.do === 'rename') ok = !!text.trim() && (await store.renameCategory(o.cat, o.sub, text.trim()));
		else {
			const [category, subcategory] = moveTo ? moveTo.split('\u0000') : ['', ''];
			ok = await store.removeCategory(o.cat, o.sub, moveTo ? { category, subcategory } : null);
		}
		busy = false;
		if (ok) open = null;
	}
	const named = (o: Open) => (o.do === 'add' ? o.parent : o.sub ? `${o.cat} › ${o.sub}` : o.cat);
</script>

<div class="top">
	<Segment label="Kind of category" value={kind} onpick={(v) => (kind = v)} options={[{ id: 'expense', label: 'Money out' }, { id: 'income', label: 'Money in' }]} />
	<Button small icon="plus" disabled={store.offline} onclick={() => start({ do: 'add', parent: '' })}>Add</Button>
</div>

<ul class="groups">
	{#each cats as c (c.id)}
		<li class="card group">
			<div class="row head">
				<span class="dot" style:--c={c.color || 'var(--dim-2)'}><CatIcon glyph={c.icon} size={18} /></span>
				<span class="name"><b>{c.name}</b>{#if count(c.name)}<span class="n">{paymentsText(count(c.name))}</span>{/if}</span>
				<Menu items={menu(c)} label={`More for ${c.name}`} />
			</div>
			{#if c.subcategories?.length}
				<ul class="subs">
					{#each c.subcategories as s, i (s + ':' + i)}
						<li class="row sub">
							<span class="glyph"><CatIcon glyph={c.subIcons?.[s] || c.icon} size={16} /></span>
							<span class="name">{s}{#if count(c.name, s)}<span class="n">{paymentsText(count(c.name, s))}</span>{/if}</span>
							<Menu items={menu(c, s)} label={`More for ${s}`} />
						</li>
					{/each}
				</ul>
			{/if}
		</li>
	{/each}
</ul>

{#if open}
	{@const o = open}
	<Sheet title={o.do === 'add' ? (o.parent ? `New subcategory in ${o.parent}` : `New ${kind === 'income' ? 'money in' : 'money out'} category`) : o.do === 'rename' ? `Rename ${named(o)}` : `Delete ${named(o)}?`} onclose={close}>
		{#if o.do === 'delete'}
			<p class="what">
				{#if doomed.n}{paymentsText(doomed.n)} {doomed.n === 1 ? 'uses' : 'use'} it{doomed.subs ? ` or its ${doomed.subs} subcategories` : ''}.{:else}No payment uses it{doomed.subs ? `. Its ${doomed.subs} subcategories go too` : ''}.{/if}
			</p>
			{#if doomed.n}
				<label class="field">Move {doomed.n === 1 ? 'it' : 'them'} to
					<select bind:value={moveTo} aria-label="Move the payments to">
						<option value="">No category</option>
						{#each targets as t (t.value)}<option value={t.value}>{t.label}</option>{/each}
					</select>
				</label>
			{/if}
			<p class="hint"><Icon name="undo" size={14} />Undo in the message after it brings everything back.</p>
		{:else}
			<label class="field">Name
				<!-- svelte-ignore a11y_autofocus -->
				<input bind:value={text} maxlength="40" autofocus onkeydown={(e) => e.key === 'Enter' && void save()} />
			</label>
		{/if}
		{#snippet foot()}
			<Button kind="quiet" onclick={close}>Cancel</Button>
			<Button kind={o.do === 'delete' ? 'danger' : 'main'} disabled={busy || (o.do !== 'delete' && !text.trim())} onclick={() => void save()}>{o.do === 'delete' ? 'Delete' : o.do === 'add' ? 'Add' : 'Save'}</Button>
		{/snippet}
	</Sheet>
{/if}

<style>
	.top { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 4px 0 14px; }
	.groups { list-style: none; margin: 0; padding: 0; display: grid; gap: 10px; }
	.group { padding: 4px 4px 4px 0; }
	.row { display: grid; grid-template-columns: auto 1fr auto; align-items: center; gap: 12px; min-height: 48px; padding-left: 14px; }
	.dot { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; color: var(--c); background: color-mix(in oklab, var(--c) 16%, transparent); }
	.name { display: flex; flex-direction: column; min-width: 0; }
	.name b { font-weight: 600; }
	.n { color: var(--dim-1); font-size: 13px; }
	.subs { list-style: none; margin: 0 0 4px; padding: 0 0 0 30px; }
	.sub { min-height: 44px; border-top: 1px solid var(--sep); }
	.glyph { width: 24px; display: grid; place-items: center; color: var(--dim-1); }
	.what { margin: 0 0 14px; }
	.hint { display: flex; align-items: center; gap: 6px; color: var(--dim-1); font-size: 13px; margin: 14px 0 0; }
	.field { display: grid; gap: 6px; color: var(--dim-1); font-size: 13px; }
	.field input, .field select { font: inherit; font-size: 16px; color: var(--fg); background: var(--surface); border: 1px solid var(--sep); border-radius: var(--r-md); padding: 12px; }
</style>
